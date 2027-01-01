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

/// Cells as what they show, to compare screens by: their text, style but
/// for its link, width, and link, as a screen's links are numbered its own
/// way.
fn texts(s: &Screen, cells: &[vt::Cell]) -> Vec<(String, vt::Style, usize, Option<String>)> {
    cells.iter().map(|cell| (s.text(cell).to_owned(), cell.style.unlinked(), cell.width(), s.link(cell).map(str::to_owned))).collect()
}

/// Everything a Screen shows: every cell of its rows and its history, and
/// its cursor.
fn observe(s: &Screen) -> impl PartialEq + std::fmt::Debug {
    let (cols, rows) = s.size();
    let lines: Vec<_> = (0..rows as usize).map(|r| texts(s, s.line(r))).collect();
    let history: Vec<_> = (0..s.history_len()).map(|i| s.history_line(i)).collect();
    // And which rows go on in the next, as autowrap took their text there.
    let wrapped: Vec<_> = (0..rows as usize).map(|r| s.line(r).last().is_some_and(vt::Cell::wrapped)).collect();
    let history_wrapped: Vec<_> = (0..s.history_len()).map(|i| s.history_wrapped(i)).collect();
    (cols, lines, history, wrapped, history_wrapped, s.cursor(), s.modes(), s.title().to_owned(), s.records().to_vec(), s.cell_pixels(), pictures(s))
}

/// Everything a screen holds of images: each image with its serial; each
/// place shown, in the order they are drawn, with its image's serial; and
/// whether an image is coming in chunks.
fn pictures(s: &Screen) -> impl PartialEq + std::fmt::Debug {
    let images: Vec<_> = s.images().iter().map(|i| (i.serial, i.id, i.number, i.format, i.width, i.height, i.data.clone())).collect();
    let places: Vec<_> = s.placements().iter().map(|p| (p.image.serial, p.id, p.row, p.col, p.cols, p.rows, p.source, p.offset, p.fit, p.z)).collect();
    (images, places, s.image_loading())
}

/// Bytes that exercise the engine; each is cut at every point in turn.
const CORPUS: &[(u16, u16, &[u8])] = &[
    // Status reports: records with ids, one replaced, some cleared, then a
    // prompt that drops the ones still working.
    (10, 2, b"\x1b]7501;state=working:app=claude-code:progress=40:msg=UmVhZGluZyBmaWxlcw==\x1b\\a\x1b]7501;state=done:id=u:title=Rml4IGl0\x07\x1b]7501;state=blocked:id=t:kind=permission\x07b\x1b]7501;state=clear:id=t\x07\x1b]133;A\x07c"),
    // A pen with everything set takes more parameters than one sequence of
    // a snapshot may carry.
    (10, 2, b"\x1b[1;2;3;5;7;8;9;53;4:3;38;2;1;2;3;48;2;4;5;6;58:2::7:8:9ma\x1b[1"),
    // Strings: a title by BEL and by ST, one cut off by CAN, one by another
    // escape sequence, and the ones no screen shows.
    (10, 2, "a\x1b]0;t\u{e9}tle\x07b\x1b]2;x\x1b\\c\x1b]2;no\x18d\x1b]1;icon\x1b[1me".as_bytes()),
    (10, 2, b"a\x1bP1$qm\x1b\\b\x1bP\x07data\x1b\\c\x1b_Gi=1;AAAA\x1b\\d\x1b^pm\x1b\\e\x1bXsos\x1b\\f"),
    (10, 2, b"\x1bP<<ignored\x1b\\a\x1b]2;\x1b\\b"),
    (12, 3, "héllo ✓ wörld 🌕".as_bytes()),
    // Wide characters: one wrapped whole, then halves overwritten, erased,
    // deleted and pushed out, also in insert mode; then one repeated.
    (5, 3, "ab日本\x1b[1;2H月\x1b[2;2H\x1b[X\x1b[1;1H\x1b[@\x1b[4hx\x1b[4l\x1b[3;1H日\x1b[2b".as_bytes()),
    (4, 2, "\x1b[?7labc日d\x1b[?7h\x1b[1;4H日".as_bytes()),
    // Clusters: a combining mark, an emoji sequence, a flag, one widened
    // at the edge; then neighbours that would join if printed one after
    // the other: a lone regional indicator after another, a number sign,
    // a vowel sign after a blank, a consonant after a virama.
    (6, 3, "e\u{301}\u{1f468}\u{200d}\u{1f469}\u{1f1f9}\u{1f1f7}\u{2764}\u{fe0f}x\u{2764}\u{fe0f}".as_bytes()),
    (8, 2, "\u{1f1f9}\x1b[m\u{1f1f7}\u{600}\x1b[m1\x1b[1;7H\u{93f}\r\n\u{915}\u{94d}\x1b[m\u{937}".as_bytes()),
    // A wide character printed in insert mode, where a snapshot must not
    // move what follows it.
    (6, 1, "abcd\x1b[1;1H\x1b[4h日\x1b[4lx".as_bytes()),
    // And a cluster that grows wide in insert mode.
    (6, 1, "abcd\x1b[1;1H\x1b[4h\u{2764}\u{fe0f}\x1b[4lx".as_bytes()),
    (10, 3, b"ab\x1b[2;3Hcd"),
    // A control inside a sequence acts at once; the sequence goes on.
    (10, 3, b"x\x1b[2;\n3Hy"),
    (5, 2, b"abcdefgh\r\nij"),
    // An abandoned sequence, and a malformed character.
    (10, 2, b"a\x1b[3\x18b\xe2\x82c"),
    // A sequence that went wrong is ignored up to its final byte.
    (10, 2, b"a\x1b[?1<2Hz"),
    // Styles, in history and on screen, and the pen left set at the end.
    // Erasing in a background color, and rows scrolled in with it.
    (5, 3, b"abcdefghijklmno\x1b[2;3H\x1b[44m\x1b[K\x1b[1J\x1b[0mz\x1b[45m\r\n\r\n\r\ny"),
    (4, 2, b"a\r\nb\x1b[41mc\x1b[0m\r\nd"),
    // A saved cursor with its pen; then one saved with a pending wrap in
    // origin mode.
    (5, 4, b"\x1b[2;3H\x1b[31m\x1b7\x1b[0m\x1b[4;1Hxy\x1b8z"),
    (5, 4, b"\x1b[2;3r\x1b[?6habcde\x1b7\x1b[?6l\x1b[4;1Hq\x1b8r\x1b[2;2Hs"),
    // Autowrap off, insert mode, newline mode, each set and then reset.
    (5, 3, b"\x1b[?7labcdefg\x1b[4h\x1b[1GXY\x1b[20h\nZ\x1b[?7h\x1b[4l\x1b[20l\nW"),
    // Tab stops of one's own; REP right after a cut, also at the edge, in
    // insert mode and with autowrap off.
    (20, 2, b"\x1b[3g\x1b[4G\x1bH\x1b[12G\x1bH\x1b[1G\tA\tB\tC"),
    (10, 2, b"ab\x1b[2bc\x1b[3b"),
    (5, 2, b"abcde\x1b[2b"),
    (5, 2, b"xyz\x1b[1G\x1b[4hab\x1b[2b"),
    (5, 2, b"\x1b[?7labcde\x1b[2b"),
    // Every mode a program can set, and the keyboard stack.
    (5, 2, b"\x1b[?25l\x1b[?1h\x1b=\x1b[?2004h\x1b[?1004h\x1b[?1002h\x1b[?1006h\x1b[?1007l\x1b[?2026h\x1b[?5h\x1b[5 q\x1b[?12l\x1b[>1u\x1b[>3u\x1b[=9;2u\x1b[>4;2mx"),
    (5, 2, b"\x1b[?9h\x1b[?1015hx\x1b[?1003h\x1b[?1005h\x1b[?1016hy\x1b[?12h\x1b[4 q"),
    (5, 2, b"\x1b[?12hx\x1b[?12ly"),
    // The alternate screen over a main screen with history, each with its
    // own saved cursor and keyboard flags, left again at the end.
    (5, 3, b"main\r\n2\r\n3\r\n4\x1b[>1u\x1b[1;2H\x1b7\x1b[?1049halt\r\nxy\x1b[>2u\x1b[2;2H\x1b7z\x1b[44m\r\n\r\nw\x1b[?1049lq"),
    (4, 2, b"\x1b[?47ha\x1b[?6h\x1b[2;2Hb\x1b[?47lc"),
    // Still on the alternate screen at the end.
    (5, 2, b"m\x1b[?1049halt\r\nab\x1b[1;1Hz"),
    // A scroll region, scrolled both ways.
    (6, 5, b"0\r\n1\r\n2\r\n3\r\n4\x1b[2;4r\x1b[4;1H\nx\nyz\x1bM\x1bMw\x1b[Lv"),
    // Images: one sent and put at once, answered; one by number in chunks,
    // put stretched below; the screen scrolled; the first deleted, and a
    // third coming in chunks at the end.
    (6, 4, b"\x1b_Ga=T,i=1,f=24,s=1,v=1,c=2,r=1;AAAA\x1b\\x\x1b_Ga=t,I=3,f=24,s=2,v=1,q=2,m=1;AAAA\x1b\\\x1b_Gm=0;AAAA\x1b\\\x1b_Ga=p,I=3,c=1,r=2,z=-1\x1b\\\r\n\r\n\r\ny\x1b_Ga=d,d=i,i=1\x1b\\\x1b_Ga=T,i=2,f=32,s=1,v=1,m=1;AA\x1b\\"),
    (6, 2, b"\x1b[1;38;2;10;20;30mab\x1b[4:3;58:5:9mcd\r\n\x1b[0;41m  e\x1b[49m\r\nf\x1b[7;92mg\x1b[38:5:200mhijkl\x1b[0;3m"),
];

/// What a snapshot asked of whoever reads the screen it brought, which has
/// its title from it.
fn raised(rebuilt: &mut Screen) -> Vec<vt::Event> {
    rebuilt.take_events().into_iter().filter(|event| !matches!(event, vt::Event::Title(_))).collect()
}

#[test]
fn a_snapshot_taken_between_any_two_bytes_continues_exactly_like_the_original() {
    for &(cols, rows, bytes) in CORPUS {
        for split in 0..=bytes.len() {
            let (before, after) = bytes.split_at(split);
            let mut original = Screen::new(cols, rows);
            original.feed(before);
            // What happened before the cut happened once, before it.
            original.take_events();
            let mut rebuilt = Screen::new(cols, rows);
            rebuilt.feed(&original.snapshot());
            assert_eq!(raised(&mut rebuilt), [], "a snapshot does nothing but draw");
            original.feed(after);
            rebuilt.feed(after);
            let input = String::from_utf8_lossy(bytes);
            assert_eq!(observe(&rebuilt), observe(&original), "{input:?} cut after {split} bytes");
            assert_eq!(rebuilt.take_events(), original.take_events(), "{input:?} cut after {split} bytes");
        }
    }
}

#[test]
fn sgr_sets_the_style_of_the_text_that_follows() {
    use vt::{Attrs, Color, Style};
    let s = screen(10, 1, b"a\x1b[1;31mb\x1b[0mc");
    let bold_red = Style { fg: Color::indexed(1), attrs: Attrs::BOLD, ..Style::default() };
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
        ("32;45", Style { fg: Color::indexed(2), bg: Color::indexed(5), ..d }),
        ("92;105", Style { fg: Color::indexed(10), bg: Color::indexed(13), ..d }),
        ("38;5;208", fg(Color::indexed(208))),
        ("48;5;17", bg(Color::indexed(17))),
        ("38;2;1;2;3", fg(Color::rgb(1, 2, 3))),
        ("48;2;4;5;6", bg(Color::rgb(4, 5, 6))),
        ("38:5:208", fg(Color::indexed(208))),
        ("38:2::1:2:3", fg(Color::rgb(1, 2, 3))),
        ("38:2:0:1:2:3", fg(Color::rgb(1, 2, 3))),
        ("38:2:1:2:3", fg(Color::rgb(1, 2, 3))),
        ("58:2::9:8:7", Style { underline_color: Color::rgb(9, 8, 7), ..d }),
        ("58;5;3", Style { underline_color: Color::indexed(3), ..d }),
        ("58;5;3;59", d),
        ("31;39", d),
        ("41;49", d),
        // What follows a color is read as usual.
        ("38;5;1;1", Style { fg: Color::indexed(1), attrs: Attrs::BOLD, ..d }),
        ("38:5:1;1", Style { fg: Color::indexed(1), attrs: Attrs::BOLD, ..d }),
        ("38;2;1;2;3;4", Style { fg: Color::rgb(1, 2, 3), underline: Underline::Single, ..d }),
    ];
    for (params, expected) in cases {
        let s = screen(4, 1, format!("\x1b[{params}mx").as_bytes());
        assert_eq!(s.line(0)[0].style, expected, "CSI {params} m");
    }
}

#[test]
fn cursor_movement_goes_where_xterm_goes_and_stops_at_the_edges() {
    use vt::Cursor;
    // From row 3, column 4 (counted from 1) of a 10 x 5 screen; xterm's
    // control sequences, columns and rows counted from 0 in the results.
    let cases: [(&str, (usize, usize)); 21] = [
        ("\x1b[2A", (0, 3)),
        ("\x1b[9A", (0, 3)),
        ("\x1b[A", (1, 3)),
        ("\x1b[B", (3, 3)),
        ("\x1b[9B", (4, 3)),
        ("\x1b[2C", (2, 5)),
        ("\x1b[99C", (2, 9)),
        ("\x1b[2D", (2, 1)),
        ("\x1b[9D", (2, 0)),
        ("\x1b[0D", (2, 2)),
        ("\x1b[E", (3, 0)),
        ("\x1b[2F", (0, 0)),
        ("\x1b[7G", (2, 6)),
        ("\x1b[7`", (2, 6)),
        ("\x1b[5d", (4, 3)),
        ("\x1b[2a", (2, 5)),
        ("\x1b[e", (3, 3)),
        ("\x1b[0;0H", (0, 0)),
        ("\x1b[99;99H", (4, 9)),
        ("\x1b[4f", (3, 0)),
        // From a pending wrap, left counts from the last column.
        ("\x1b[1;1Habcdefghij\x1b[D", (0, 8)),
    ];
    for (bytes, (row, col)) in cases {
        let s = screen(10, 5, format!("\x1b[3;4H{bytes}").as_bytes());
        assert_eq!(s.cursor(), Cursor { row, col }, "{bytes:?}");
    }
}

#[test]
fn erasing_blanks_cells_in_the_current_background_and_keeps_the_cursor() {
    use vt::{Cell, Color, Cursor, Style};
    // A full 5 x 3 screen with the cursor on the "h" (row 1, column 2).
    let full = "abcdefghijklmno\x1b[2;3H";
    let cases: [(&str, [&str; 3]); 11] = [
        ("\x1b[J", ["abcde", "fg", ""]),
        ("\x1b[1J", ["", "   ij", "klmno"]),
        ("\x1b[2J", ["", "", ""]),
        ("\x1b[K", ["abcde", "fg", "klmno"]),
        ("\x1b[1K", ["abcde", "   ij", "klmno"]),
        ("\x1b[2K", ["abcde", "", "klmno"]),
        ("\x1b[X", ["abcde", "fg ij", "klmno"]),
        ("\x1b[2X", ["abcde", "fg  j", "klmno"]),
        ("\x1b[9X", ["abcde", "fg", "klmno"]),
        // Erasing drops a pending wrap: the next character stays on its row.
        ("\x1b[1;1Habcde\x1b[Kx", ["abcdx", "fghij", "klmno"]),
        ("\x1b[1;1Habcde\x1b[Xx", ["abcdx", "fghij", "klmno"]),
    ];
    for (bytes, rows) in cases {
        let s = screen(5, 3, format!("{full}{bytes}").as_bytes());
        assert_eq!(s.rows(), rows, "{bytes:?}");
    }
    let s = screen(5, 3, format!("{full}\x1b[1;41m\x1b[K").as_bytes());
    assert_eq!(s.cursor(), Cursor { row: 1, col: 2 });
    let background = Cell::new(' ', Style { bg: Color::indexed(1), ..Style::default() });
    assert_eq!(s.line(1)[2..], [background; 3], "only the background is kept");

    let s = screen(5, 2, b"1\r\n2\r\n3\x1b[3J");
    assert_eq!((s.history(), s.rows()), (vec![], vec!["2".to_owned(), "3".to_owned()]), "ED 3 clears history only");
}

#[test]
fn a_line_feed_that_scrolls_brings_in_a_row_of_the_current_background() {
    use vt::{Cell, Color, Style};
    // Background color erase, which xterm-256color's terminfo promises.
    let s = screen(3, 2, b"a\r\nb\x1b[44m\r\n\x1b[0mc");
    let blue = Cell::new(' ', Style { bg: Color::indexed(4), ..Style::default() });
    assert_eq!(s.line(1), [Cell::new('c', Style::default()), blue, blue]);
}

#[test]
fn scrolling_stays_inside_the_scroll_region_and_keeps_history_only_from_the_top() {
    // Rows 0 to 4 hold their own number; the region is rows 2 to 4 counted
    // from 1, so "0" and "4" lie outside it. xterm keeps the rows scrolled
    // off a region only when the region starts at the top of the screen.
    let rows = "0\r\n1\r\n2\r\n3\r\n4";
    let cases: [(&str, [&str; 5], &[&str]); 16] = [
        ("\x1b[2;4r\x1b[4;1H\n", ["0", "2", "3", "", "4"], &[]),
        ("\x1b[2;4r\x1b[4;3H\x1bD", ["0", "2", "3", "", "4"], &[]),
        ("\x1b[2;4r\x1b[4;3H\x1bE", ["0", "2", "3", "", "4"], &[]),
        ("\x1b[2;4r\x1b[2;1H\x1bM", ["0", "", "1", "2", "4"], &[]),
        ("\x1b[2;4r\x1b[S", ["0", "2", "3", "", "4"], &[]),
        ("\x1b[2;4r\x1b[2S", ["0", "3", "", "", "4"], &[]),
        ("\x1b[2;4r\x1b[T", ["0", "", "1", "2", "4"], &[]),
        ("\x1b[2;4r\x1b[3;1H\x1b[L", ["0", "1", "", "2", "4"], &[]),
        ("\x1b[2;4r\x1b[3;1H\x1b[2M", ["0", "1", "", "", "4"], &[]),
        ("\x1b[2;4r\x1b[3;1H\x1b[M", ["0", "1", "3", "", "4"], &[]),
        // Inserting or deleting lines outside the region does nothing.
        ("\x1b[2;4r\x1b[5;1H\x1b[L", ["0", "1", "2", "3", "4"], &[]),
        // Below the region, at the bottom of the screen: no scrolling.
        ("\x1b[2;4r\x1b[5;1H\n", ["0", "1", "2", "3", "4"], &[]),
        ("\x1b[1;3r\x1b[3;1H\n", ["1", "2", "", "3", "4"], &["0"]),
        // A region of one row is refused; no parameters mean the whole screen.
        ("\x1b[3;3r\x1b[5;1H\n", ["1", "2", "3", "4", ""], &["0"]),
        ("\x1b[2;4r\x1b[r\x1b[5;1H\n", ["1", "2", "3", "4", ""], &["0"]),
        ("\x1b[1;1H\x1bM", ["", "0", "1", "2", "3"], &[]),
    ];
    for (bytes, expected, history) in cases {
        let s = screen(10, 5, format!("{rows}{bytes}").as_bytes());
        assert_eq!((s.rows(), s.history()), (expected.map(String::from).to_vec(), history.iter().map(|r| r.to_string()).collect()), "{bytes:?}");
    }
}

#[test]
fn origin_mode_counts_from_the_scroll_region_and_the_margins_stop_the_cursor() {
    use vt::Cursor;
    // A 10 x 5 screen with the region on rows 2 to 4 counted from 1.
    let cases: [(&str, (usize, usize)); 12] = [
        ("\x1b[?6h", (1, 0)),
        ("\x1b[?6h\x1b[2;3H", (2, 2)),
        ("\x1b[?6h\x1b[9;1H", (3, 0)),
        ("\x1b[?6h\x1b[9A", (1, 0)),
        ("\x1b[?6h\x1b[2d", (2, 0)),
        ("\x1b[?6h\x1b[2;2H\x1b[?6l", (0, 0)),
        // Without origin mode: up and down stop at a margin they start inside.
        ("\x1b[4;1H\x1b[9A", (1, 0)),
        ("\x1b[1;1H\x1b[A", (0, 0)),
        ("\x1b[2;1H\x1b[9B", (3, 0)),
        ("\x1b[5;1H\x1b[B", (4, 0)),
        ("\x1b[3;5H\x1b[9F", (1, 0)),
        // A line feed drops a pending wrap: the cursor stays in the last column.
        ("\x1b[r\x1b[1;6Habcde\n", (1, 9)),
    ];
    for (bytes, (row, col)) in cases {
        let s = screen(10, 5, format!("\x1b[2;4r{bytes}").as_bytes());
        assert_eq!(s.cursor(), Cursor { row, col }, "{bytes:?}");
    }
}

#[test]
fn a_saved_cursor_keeps_its_position_pen_origin_mode_and_pending_wrap() {
    use vt::{Color, Style};
    let red = Style { fg: Color::indexed(1), ..Style::default() };
    // ESC 7 and ESC 8 (DECSC, DECRC), and xterm's CSI s and CSI u.
    for (save, restore) in [("\x1b7", "\x1b8"), ("\x1b[s", "\x1b[u")] {
        let s = screen(5, 3, format!("\x1b[2;3H\x1b[31m{save}\x1b[3;5H\x1b[0m{restore}x").as_bytes());
        assert_eq!((s.rows(), s.line(1)[2].style), (vec!["".into(), "  x".into(), "".into()], red), "{save:?}");
    }
    // Restoring what was never saved goes home with the default pen.
    let s = screen(5, 3, b"\x1b[31m\x1b[3;3H\x1b8x");
    assert_eq!((s.rows(), s.line(0)[0].style), (vec!["x".into(), "".into(), "".into()], Style::default()));
    // A pending wrap comes back too: the next character wraps.
    assert_eq!(screen(5, 3, b"abcde\x1b7\x1b[3;1H\x1b8x").rows(), ["abcde", "x", ""]);
    // So does origin mode: positions count from the region again.
    let s = screen(5, 4, b"\x1b[2;3r\x1b[?6h\x1b7\x1b[?6l\x1b8\x1b[1;1Hx");
    assert_eq!(s.rows(), ["", "x", "", ""]);
}

#[test]
fn autowrap_insert_and_newline_modes_change_where_text_and_line_feeds_land() {
    let cases: [(&[u8], [&str; 2]); 6] = [
        // DECAWM off: text at the right edge overwrites the last column.
        (b"\x1b[?7labcdefg", ["abcdg", ""]),
        (b"\x1b[?7l\x1b[?7habcdefg", ["abcde", "fg"]),
        // IRM: text pushes the rest of the row right; what passes the edge is lost.
        (b"abcd\x1b[1G\x1b[4hXY", ["XYabc", ""]),
        (b"abcd\x1b[1G\x1b[4h\x1b[4lXY", ["XYcd", ""]),
        // LNM: a line feed also returns the carriage.
        (b"\x1b[20ha\nb", ["a", "b"]),
        (b"\x1b[20h\x1b[20la\nb", ["a", " b"]),
    ];
    for (bytes, rows) in cases {
        assert_eq!(screen(5, 2, bytes).rows(), rows, "{:?}", String::from_utf8_lossy(bytes));
    }
}

#[test]
fn backspace_and_tabs_move_along_the_row() {
    let cases: [(&[u8], &str); 11] = [
        (b"abc\x08X", "abX"),
        (b"\x08\x08X", "X"),
        // From a pending wrap, backspace counts from the last column.
        (b"abcdefghijklmnopqrst\x08X", "abcdefghijklmnopqrXt"),
        (b"a\tb", "a       b"),
        (b"\t\t\tX", "                   X"),
        // HTS sets a stop, TBC clears one or all of them.
        (b"\x1b[3g\x1b[4G\x1bH\x1b[1G\tX", "   X"),
        (b"\x1b[3g\tX", "                   X"),
        (b"\x1b[9G\x1b[g\x1b[1G\tX", "                X"),
        // CHT and CBT move by stops.
        (b"\x1b[2IX", "                X"),
        (b"\x1b[19G\x1b[ZX", "                X"),
        (b"\x1b[19G\x1b[3ZX", "X"),
    ];
    for (bytes, row) in cases {
        assert_eq!(screen(20, 1, bytes).rows(), [row], "{:?}", String::from_utf8_lossy(bytes));
    }
}

#[test]
fn characters_are_inserted_deleted_and_repeated_within_the_row() {
    use vt::{Cell, Color, Style};
    let cases: [(&[u8], &str); 5] = [
        (b"abcde\x1b[3G\x1b[2@", "ab  cde"),
        (b"abcdefghij\x1b[3G\x1b[2@", "ab  cdefgh"),
        (b"abcde\x1b[2G\x1b[2P", "ade"),
        (b"x\x1b[3b", "xxxx"),
        (b"ab\x1b[2bc", "abbbc"),
    ];
    for (bytes, row) in cases {
        assert_eq!(screen(10, 1, bytes).rows(), [row], "{:?}", String::from_utf8_lossy(bytes));
    }
    // What is inserted or pulled in is blank in the pen's background.
    let blue = Cell::new(' ', Style { bg: Color::indexed(4), ..Style::default() });
    let s = screen(5, 1, b"abcde\x1b[44m\x1b[2G\x1b[@\x1b[4G\x1b[P");
    assert_eq!(s.line(0)[1], blue);
    assert_eq!(s.line(0)[4], blue);
}

/// The replies a program's queries got, joined.
fn replies(s: &mut Screen) -> Vec<u8> {
    let mut all = Vec::new();
    for event in s.take_events() {
        if let vt::Event::Reply(bytes) = event {
            all.extend(bytes);
        }
    }
    all
}

#[test]
fn queries_are_answered_as_events_the_way_xterm_answers_them() {
    vt::set_version("1.2.3");
    let cases: [(&[u8], &[u8]); 9] = [
        // Primary device attributes: a VT220 with ANSI colors.
        (b"\x1b[c", b"\x1b[?62;22c"),
        (b"\x1b[0c", b"\x1b[?62;22c"),
        // Secondary device attributes.
        (b"\x1b[>c", b"\x1b[>1;1;0c"),
        // Device status, and the cursor position, counted from 1.
        (b"\x1b[5n", b"\x1b[0n"),
        (b"\x1b[3;4H\x1b[6n", b"\x1b[3;4R"),
        // In origin mode the position counts from the scroll region.
        (b"\x1b[2;4r\x1b[?6h\x1b[2;3H\x1b[6n", b"\x1b[2;3R"),
        // From a pending wrap, the last column.
        (b"\x1b[1;1Habcdefghij\x1b[6n", b"\x1b[1;10R"),
        // Two queries, two answers, in order.
        (b"\x1b[5n\x1b[6n", b"\x1b[0n\x1b[1;1R"),
        // XTVERSION: programs draw images only on terminals they know by
        // the first word.
        (b"\x1b[>q", b"\x1bP>|ghostty (Moonship 1.2.3)\x1b\\"),
    ];
    for (bytes, reply) in cases {
        let mut s = screen(10, 5, bytes);
        assert_eq!(replies(&mut s), reply, "{:?}", String::from_utf8_lossy(bytes));
        assert!(s.take_events().is_empty(), "each event is taken once");
    }
}

#[test]
fn a_bell_is_an_event() {
    let mut s = screen(10, 1, b"a\x07b");
    assert_eq!(s.take_events(), [vt::Event::Bell]);
    assert_eq!(s.rows(), ["ab"]);
}

#[test]
fn resizing_keeps_the_rows_around_the_cursor_and_moves_history_in_and_out() {
    use vt::Cursor;
    // (cols, rows, bytes, new cols, new rows) -> rows, history, cursor
    type Case = ((u16, u16, &'static [u8], u16, u16), &'static [&'static str], &'static [&'static str], (usize, usize));
    let cases: [Case; 6] = [
        // Wider: a pending wrap becomes an ordinary column.
        ((5, 2, b"abcde", 8, 2), &["abcdef", ""], &[], (0, 6)),
        // Narrower: the line wraps anew, the cursor keeping its place in it.
        ((8, 2, b"abcdefg", 5, 2), &["abcde", "fgf"], &[], (1, 3)),
        // Shorter: blank rows below the cursor go first...
        ((5, 4, b"a\r\nb", 5, 2), &["a", "bf"], &[], (1, 2)),
        // ...then rows above it, into history.
        ((5, 3, b"a\r\nb\r\nc", 5, 2), &["b", "cf"], &["a"], (1, 2)),
        // Taller: history comes back above.
        ((5, 2, b"a\r\nb\r\nc", 5, 3), &["a", "b", "cf"], &[], (2, 2)),
        ((5, 2, b"a", 5, 3), &["af", "", ""], &[], (0, 2)),
    ];
    for ((cols, rows, bytes, new_cols, new_rows), expected, history, (row, col)) in cases {
        let mut s = screen(cols, rows, bytes);
        s.resize(new_cols, new_rows);
        s.feed(b"f");
        let input = String::from_utf8_lossy(bytes);
        assert_eq!((s.size(), s.rows(), s.history()), ((new_cols, new_rows), expected.map_to_vec(), history.map_to_vec()), "{input:?}");
        assert_eq!(s.cursor(), Cursor { row, col }, "{input:?}");
    }
    // The scroll region goes back to the whole screen.
    let mut s = screen(5, 3, b"1\r\n2\r\n3\x1b[1;2r");
    s.resize(6, 3);
    s.feed(b"\x1b[3;1H\n4");
    assert_eq!(s.rows(), ["2", "3", "4"]);
}

trait ToStrings {
    fn map_to_vec(&self) -> Vec<String>;
}

impl ToStrings for [&str] {
    fn map_to_vec(&self) -> Vec<String> {
        self.iter().map(|s| s.to_string()).collect()
    }
}

#[test]
fn a_snapshot_taken_after_a_resize_continues_exactly_like_the_original() {
    for &(cols, rows, bytes) in CORPUS {
        for split in 0..=bytes.len() {
            let (before, after) = bytes.split_at(split);
            let mut original = Screen::new(cols, rows);
            original.feed(before);
            original.resize(cols + 3, rows.saturating_sub(1).max(1));
            let (new_cols, new_rows) = original.size();
            let mut rebuilt = Screen::new(new_cols, new_rows);
            rebuilt.feed(&original.snapshot());
            original.feed(after);
            rebuilt.feed(after);
            let input = String::from_utf8_lossy(bytes);
            assert_eq!(observe(&rebuilt), observe(&original), "{input:?} cut after {split} bytes");
        }
    }
}

#[test]
fn modes_a_program_sets_are_there_for_whoever_draws_it_or_types_into_it() {
    use vt::{CursorShape, Modes, MouseFormat, MouseTracking};
    let d = Modes::default();
    assert!(d.cursor_visible && d.autowrap && !d.bracketed_paste && d.alternate_scroll, "the defaults");
    let cases: Vec<(&[u8], Modes)> = vec![
        (b"\x1b[?25l", Modes { cursor_visible: false, ..d }),
        (b"\x1b[?25l\x1b[?25h", d),
        (b"\x1b[?1h", Modes { app_cursor_keys: true, ..d }),
        (b"\x1b=", Modes { app_keypad: true, ..d }),
        (b"\x1b=\x1b>", d),
        (b"\x1b[?2004h", Modes { bracketed_paste: true, ..d }),
        (b"\x1b[?1004h", Modes { focus_events: true, ..d }),
        (b"\x1b[?9h", Modes { mouse: MouseTracking::Press, ..d }),
        (b"\x1b[?1000h", Modes { mouse: MouseTracking::PressRelease, ..d }),
        (b"\x1b[?1002h", Modes { mouse: MouseTracking::Drag, ..d }),
        (b"\x1b[?1003h", Modes { mouse: MouseTracking::Motion, ..d }),
        (b"\x1b[?1003h\x1b[?1003l", d),
        (b"\x1b[?1006h", Modes { mouse_format: MouseFormat::Sgr, ..d }),
        (b"\x1b[?1005h", Modes { mouse_format: MouseFormat::Utf8, ..d }),
        (b"\x1b[?1015h", Modes { mouse_format: MouseFormat::Urxvt, ..d }),
        (b"\x1b[?1016h", Modes { mouse_format: MouseFormat::SgrPixels, ..d }),
        (b"\x1b[?1007l", Modes { alternate_scroll: false, ..d }),
        (b"\x1b[?1007l\x1b[?1007h", d),
        (b"\x1b[?2026h", Modes { synchronized: true, ..d }),
        (b"\x1b[?5h", Modes { reverse_video: true, ..d }),
        (b"\x1b[?12h", Modes { cursor_blink: Some(true), ..d }),
        // DECSCUSR: odd shapes blink, even ones are steady; 0 gives the
        // cursor back to the user's own choice of shape and blinking.
        (b"\x1b[3 q", Modes { cursor_shape: Some(CursorShape::Underline), cursor_blink: Some(true), ..d }),
        (b"\x1b[6 q", Modes { cursor_shape: Some(CursorShape::Bar), cursor_blink: Some(false), ..d }),
        (b"\x1b[2 q", Modes { cursor_shape: Some(CursorShape::Block), cursor_blink: Some(false), ..d }),
        (b"\x1b[6 q\x1b[0 q", d),
        // The kitty keyboard protocol: push, set, pop.
        (b"\x1b[>1u", Modes { keyboard: 1, ..d }),
        (b"\x1b[>1u\x1b[>3u\x1b[<u", Modes { keyboard: 1, ..d }),
        (b"\x1b[>1u\x1b[=4;2u", Modes { keyboard: 5, ..d }),
        (b"\x1b[>7u\x1b[=2;3u", Modes { keyboard: 5, ..d }),
        (b"\x1b[>7u\x1b[=2u", Modes { keyboard: 2, ..d }),
        (b"\x1b[>1u\x1b[<9u", d),
        // Several modes in one sequence.
        (b"\x1b[?1;2004h", Modes { app_cursor_keys: true, bracketed_paste: true, ..d }),
    ];
    for (bytes, modes) in cases {
        assert_eq!(screen(10, 2, bytes).modes(), modes, "{:?}", String::from_utf8_lossy(bytes));
    }
}

#[test]
fn a_program_can_ask_whether_a_mode_is_set_and_which_keyboard_flags_it_has() {
    let cases: [(&[u8], &[u8]); 9] = [
        // DECRQM: 1 set, 2 reset, 0 unknown, 3 always set: grapheme
        // clusters, whatever a program asks.
        (b"\x1b[?2027$p", b"\x1b[?2027;3$y"),
        (b"\x1b[?2027l\x1b[?2027$p", b"\x1b[?2027;3$y"),
        (b"\x1b[?2004$p", b"\x1b[?2004;2$y"),
        (b"\x1b[?2004h\x1b[?2004$p", b"\x1b[?2004;1$y"),
        (b"\x1b[?2026$p", b"\x1b[?2026;2$y"),
        (b"\x1b[?7$p", b"\x1b[?7;1$y"),
        (b"\x1b[?31337$p", b"\x1b[?31337;0$y"),
        (b"\x1b[4h\x1b[4$p", b"\x1b[4;1$y"),
        (b"\x1b[>5u\x1b[?u", b"\x1b[?5u"),
    ];
    for (bytes, reply) in cases {
        let mut s = screen(10, 2, bytes);
        assert_eq!(replies(&mut s), reply, "{:?}", String::from_utf8_lossy(bytes));
    }
}

#[test]
fn the_alternate_screen_is_a_blank_screen_without_history_that_leaves_the_main_one_intact() {
    use vt::Cursor;
    // 1049 saves the cursor, switches and clears; leaving restores both.
    let mut s = screen(5, 2, b"a\x1b[?1049hb");
    assert_eq!((s.rows(), s.modes().alt_screen), (vec![" b".to_owned(), "".to_owned()], true));
    s.feed(b"\x1b[2;3H\x1b[?1049lc");
    assert_eq!((s.rows(), s.modes().alt_screen), (vec!["ac".to_owned(), "".to_owned()], false));
    // Rows scrolled off the alternate screen are gone.
    let s = screen(5, 2, b"x\x1b[?1049h1\r\n2\r\n3");
    assert_eq!((s.rows(), s.history()), (vec!["2".to_owned(), "3".to_owned()], vec![]));
    // 47 switches without saving the cursor; 1047 also clears on leaving.
    let s = screen(5, 2, b"a\x1b[?47h\x1b[2;1Hb\x1b[?47lc");
    assert_eq!((s.rows(), s.cursor()), (vec!["a".to_owned(), " c".to_owned()], Cursor { row: 1, col: 2 }));
    let s = screen(5, 2, b"\x1b[?1047hgone\x1b[?1047l\x1b[?1047h");
    assert_eq!(s.rows(), ["", ""]);
    // Each screen has its own saved cursor and keyboard flags.
    let s = screen(5, 2, b"\x1b[>1u\x1b[2;2H\x1b7\x1b[?1049h\x1b[>4u\x1b[1;4H\x1b7\x1b[?1049l\x1b8z");
    assert_eq!((s.rows(), s.modes().keyboard), (vec!["".to_owned(), " z".to_owned()], 1));
    // A resize reaches the screen underneath too.
    let mut s = screen(5, 3, b"1\r\n2\r\n3\x1b[?1049h");
    s.resize(5, 2);
    s.feed(b"\x1b[?1049l");
    assert_eq!((s.rows(), s.history()), (vec!["2".to_owned(), "3".to_owned()], vec!["1".to_owned()]));
}

#[test]
fn a_screen_laid_down_keeps_all_that_stood_on_both_and_loses_none_of_it_as_it_gets_narrower() {
    use vt::{Cursor, Modes};
    // A shell's two rows, then a program on the alternate screen that asked
    // for the mouse, pastes in brackets and keys of its own, drew in color
    // within margins, and ended in the middle of a sequence.
    let mut s = screen(12, 4, b"$ agent\r\nstarting\x1b[?1049h\x1b[?1000h\x1b[?1006h\x1b[?2004h\x1b[?1h\x1b[>5u\x1b[22;2t\x1b]0;Fix it\x07\x1b7");
    s.feed(b"\x1b[Hsaid a word\x1b[3;1H\x1b[44m> \x1b[2;3r\x1b(0\x1b[38;5");
    s.lay_down();
    assert_eq!((s.rows(), s.history()), (vec!["said a word".to_owned(), "".to_owned(), ">".to_owned(), "".to_owned()], vec!["$ agent".to_owned(), "starting".to_owned()]));
    assert_eq!((s.modes(), s.cursor(), s.title()), (Modes { cursor_visible: false, ..Modes::default() }, Cursor { row: 3, col: 0 }, "Fix it"));
    // What a client is given of it is the same screen.
    let mut given = Screen::new(12, 4);
    given.feed(&s.snapshot());
    assert_eq!((given.rows(), given.history(), given.modes(), given.cursor()), (s.rows(), s.history(), s.modes(), s.cursor()));
    // Narrower and shorter, then as before: every word is there.
    s.resize(6, 2);
    s.resize(12, 4);
    let all = [s.history(), s.rows()].concat();
    assert_eq!(all.iter().filter(|row| !row.is_empty()).collect::<Vec<_>>(), ["$ agent", "starting", "said a word", ">"]);
    // What comes next is plain text on a plain screen, whatever was cut off.
    let mut s = screen(12, 3, b"\x1b[?1049h\x1b[31mred\x1b[2;2r\x1b(0\x1b]0;half a ti");
    s.lay_down();
    s.feed(b"qqq\r\none\r\ntwo");
    assert_eq!((s.rows(), s.history()), (vec!["qqq".to_owned(), "one".to_owned(), "two".to_owned()], vec!["red".to_owned()]));
    assert_eq!(s.line(0)[0].style, vt::Style::DEFAULT);
}

#[test]
fn a_main_screen_laid_down_stays_as_it_is_with_the_cursor_under_its_text() {
    use vt::Cursor;
    let mut s = screen(5, 3, b"1\r\n2\r\n3\r\n4\x1b[1;1H\x1b[?25l");
    s.lay_down();
    assert_eq!((s.rows(), s.history(), s.cursor()), (vec!["2".to_owned(), "3".to_owned(), "4".to_owned()], vec!["1".to_owned()], Cursor { row: 2, col: 0 }));
    let mut s = screen(5, 3, b"1\x1b[3;3H");
    s.lay_down();
    assert_eq!((s.rows(), s.history_total(), s.cursor()), (vec!["1".to_owned(), "".to_owned(), "".to_owned()], 0, Cursor { row: 1, col: 0 }));
    // An empty one too, and one of a single row.
    let mut s = screen(5, 1, b"\x1b[?1049h");
    s.lay_down();
    assert_eq!((s.rows(), s.history_total(), s.cursor()), (vec!["".to_owned()], 0, Cursor { row: 0, col: 0 }));
}

#[test]
fn a_snapshot_on_the_alternate_screen_keeps_the_wide_character_the_main_screens_saved_cursor_waits_after() {
    // The cursor saved waiting to wrap past a wide character at the edge:
    // re-arming the wait prints that character again, on the main screen,
    // and not what the alternate screen shows there.
    let mut original = screen(4, 2, "ab\u{65e5}\x1b[?1049hzzzz".as_bytes());
    let mut rebuilt = Screen::new(4, 2);
    rebuilt.feed(&original.snapshot());
    for s in [&mut original, &mut rebuilt] {
        s.feed(b"\x1b[?1049lx");
    }
    assert_eq!(rebuilt.rows(), ["ab\u{65e5}", "x"]);
    assert_eq!(rebuilt.rows(), original.rows());
}

#[test]
fn dec_special_graphics_draw_lines_where_letters_are_sent() {
    // As ncurses draws a box under TERM=xterm-256color: smacs is ESC ( 0,
    // rmacs ESC ( B.
    let s = screen(10, 4, b"\x1b(0lqqk\r\nx  x\r\nmqqj\x1b(Bq");
    assert_eq!(s.rows(), ["\u{250c}\u{2500}\u{2500}\u{2510}", "\u{2502}  \u{2502}", "\u{2514}\u{2500}\u{2500}\u{2518}q", ""]);
    // Every character the set changes, as the VT100's table has them: 0x5f
    // a blank that is no space, then 0x60 to 0x7e.
    let s = screen(40, 1, b"\x1b(0_`abcdefghijklmnopqrstuvwxyz{|}~");
    let expected = "\u{a0}\u{25c6}\u{2592}\u{2409}\u{240c}\u{240d}\u{240a}\u{b0}\u{b1}\u{2424}\u{240b}\u{2518}\u{2510}\u{250c}\u{2514}\u{253c}\u{23ba}\u{23bb}\u{2500}\u{23bc}\u{23bd}\u{251c}\u{2524}\u{2534}\u{252c}\u{2502}\u{2264}\u{2265}\u{3c0}\u{2260}\u{a3}\u{b7}";
    assert_eq!(s.rows(), [expected]);
    // Letters and digits below 0x5f stay themselves.
    assert_eq!(screen(10, 1, b"\x1b(0AZ09^").rows(), ["AZ09^"]);
    // G1, shifted out and back in, as screen's terminfo does it.
    assert_eq!(screen(10, 1, b"\x1b)0\x0eq\x0fq").rows(), ["\u{2500}q"]);
    // The sets are saved with the cursor; a reset forgets them.
    assert_eq!(screen(10, 1, b"\x1b(0\x1b7\x1b(Bq\x1b8q").rows(), ["\u{2500}"]);
    assert_eq!(screen(10, 1, b"\x1b(0\x1bcq").rows(), ["q"]);
    // And a snapshot carries them on, the saved ones too.
    let original = screen(10, 2, b"\x1b)0\x1b7\x1b(0\x0e");
    let mut rebuilt = Screen::new(10, 2);
    rebuilt.feed(&original.snapshot());
    rebuilt.feed(b"q\x0fq\x1b8\x0eq\x0fq");
    assert_eq!(rebuilt.rows(), ["\u{2500}q", ""]);
    // The main screen's cursor saved in the special graphics, the alternate
    // screen's letters stay letters in a snapshot.
    let original = screen(10, 2, b"\x1b(0\x1b[?1049h\x1b(Bquery");
    let mut rebuilt = Screen::new(10, 2);
    rebuilt.feed(&original.snapshot());
    assert_eq!(rebuilt.rows(), original.rows());
}

/// What a terminal shows and how it takes input: what painting must carry.
fn visible(s: &Screen) -> impl PartialEq + std::fmt::Debug {
    let (cols, rows) = s.size();
    let lines: Vec<_> = (0..rows as usize).map(|r| texts(s, s.line(r))).collect();
    let m = s.modes();
    let input = (m.app_cursor_keys, m.app_keypad, m.bracketed_paste, m.focus_events, m.mouse, m.mouse_format, m.alternate_scroll, m.keyboard, m.modify_other_keys);
    let look = (m.cursor_visible, m.cursor_shape, m.cursor_blink, m.reverse_video);
    (cols, lines, s.cursor(), input, look)
}

#[test]
fn a_painter_brings_a_terminal_showing_its_last_frame_to_the_screen_as_it_is_now() {
    use vt::Painter;
    for &(cols, rows, bytes) in CORPUS {
        for chunk in [1, 3, 7, bytes.len().max(1)] {
            // A program's screen, painted as it changes onto another terminal.
            let mut inner = Screen::new(cols, rows);
            let mut outer = Screen::new(cols, rows);
            let mut painter = Painter::default();
            for (i, piece) in bytes.chunks(chunk).enumerate() {
                inner.feed(piece);
                outer.feed(&painter.paint(&inner));
                let input = String::from_utf8_lossy(bytes);
                assert_eq!(visible(&outer), visible(&inner), "{input:?} in pieces of {chunk}, after piece {i}");
            }
            // Letting go puts the other terminal's modes back as they were.
            outer.feed(&painter.release());
            let fresh = Screen::new(cols, rows);
            let modes = |s: &Screen| {
                let m = s.modes();
                ((m.app_cursor_keys, m.app_keypad, m.bracketed_paste, m.focus_events, m.mouse, m.mouse_format, m.alternate_scroll, m.keyboard, m.modify_other_keys), (m.cursor_visible, m.cursor_shape, m.cursor_blink, m.reverse_video))
            };
            assert_eq!(modes(&outer), modes(&fresh), "{:?}", String::from_utf8_lossy(bytes));
        }
    }
}

#[test]
fn strings_sent_to_the_terminal_never_reach_the_screen() {
    let strings: [&[u8]; 11] = [
        b"\x1b]0;title\x07",
        b"\x1b]0;title\x1b\\",
        b"\x1b]7501;?\x1b\\",
        "\x1b]2;caf\u{e9} \u{2713}\x07".as_bytes(),
        b"\x1bPq#0;2;0;0;0#0~~-\x1b\\",
        b"\x1bP1$qm\x1b\\",
        b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\",
        b"\x1b^private message\x1b\\",
        b"\x1bXstart of string\x1b\\",
        b"\x1b]0;abandoned\x18",
        b"\x1bPabandoned\x1a",
    ];
    for string in strings {
        let mut s = Screen::new(10, 2);
        s.feed(b"a");
        s.feed(string);
        s.feed(b"b");
        assert_eq!(s.rows(), ["ab", ""], "{:?}", String::from_utf8_lossy(string));
    }
}

#[test]
fn a_program_names_its_terminal_with_a_title() {
    let mut s = Screen::new(10, 2);
    assert_eq!(s.title(), "");
    s.feed("\x1b]2;caf\u{e9} \u{2713}\x07".as_bytes());
    assert_eq!(s.title(), "caf\u{e9} \u{2713}");
    s.feed(b"\x1b]0;both\x1b\\");
    assert_eq!(s.title(), "both");
    // The icon name is not the title.
    s.feed(b"\x1b]1;icon\x07");
    assert_eq!(s.title(), "both");
    // Control characters never reach a title, however they are written.
    s.feed("\x1b]2;a\u{85}b\x01c\u{9b}d\x07".as_bytes());
    assert_eq!(s.title(), "abcd");
    // Nor does one without a command, or without text.
    s.feed(b"\x1b]2\x07\x1b]\x07\x1b];x\x07\x1b]2x\x07");
    assert_eq!(s.title(), "abcd");
    // A string cut off or too long changes nothing.
    s.feed(b"\x1b]2;cut\x18");
    assert_eq!(s.title(), "abcd");
    let mut long = b"\x1b]2;".to_vec();
    long.resize(long.len() + vt::STRING_MAX + 1, b'x');
    s.feed(&long);
    let snapshot = s.snapshot();
    s.feed(b"\x07");
    assert_eq!(s.title(), "abcd");
    // Also when a snapshot is taken while it arrives.
    let mut copy = Screen::new(10, 2);
    copy.feed(&snapshot);
    copy.feed(b"\x07");
    assert_eq!(copy.title(), "abcd");
    // Every title fits a sidebar row's worth of reading, and more.
    let mut s = Screen::new(10, 2);
    s.feed(format!("\x1b]2;{}\x07", "\u{e9}".repeat(1000)).as_bytes());
    assert_eq!(s.title(), "\u{e9}".repeat(vt::TITLE_MAX / 2));
    s.feed(b"\x1b]2;\x07");
    assert_eq!(s.title(), "");
}

#[test]
fn a_program_saves_the_title_and_puts_it_back_as_it_leaves() {
    // As vim does: the title pushed as it starts, its own set, the one
    // before put back as it ends.
    let mut s = screen(10, 2, b"\x1b]2;shell\x07\x1b[22;2t\x1b]2;vim\x07");
    assert_eq!(s.title(), "vim");
    s.feed(b"\x1b[23;2t");
    assert_eq!(s.title(), "shell");
    // 0 is the icon's and the window's title, of which this keeps the
    // window's; 1, the icon's alone, keeps nothing.
    s.feed(b"\x1b[22;0t\x1b]2;a\x07\x1b[22;1t\x1b]2;b\x07\x1b[23;1t");
    assert_eq!(s.title(), "b");
    s.feed(b"\x1b[23;0t");
    assert_eq!(s.title(), "shell");
    // With none saved, nothing changes.
    s.feed(b"\x1b[23;2t");
    assert_eq!(s.title(), "shell");
    // Ten at most, as xterm keeps: the oldest go.
    for n in 0..12 {
        s.feed(format!("\x1b]2;{n}\x07\x1b[22;2t").as_bytes());
    }
    s.feed(b"\x1b]2;last\x07");
    for _ in 0..12 {
        s.feed(b"\x1b[23;2t");
    }
    assert_eq!(s.title(), "2");
    // A snapshot keeps them; a reset forgets them, keeping the title.
    let mut s = screen(10, 2, b"\x1b]2;one\x07\x1b[22;2t\x1b]2;two\x07\x1b[22;2t\x1b]2;three\x07");
    let mut copy = Screen::new(10, 2);
    copy.feed(&s.snapshot());
    for screen in [&mut s, &mut copy] {
        screen.feed(b"\x1b[23;2t\x1b[23;2t");
    }
    assert_eq!((s.title(), copy.title()), ("one", "one"));
    s.feed(b"\x1b]2;x\x07\x1b[22;2t\x1b]2;y\x07\x1bc\x1b[23;2t");
    assert_eq!(s.title(), "y");
}

#[test]
fn a_program_asking_the_colors_hears_the_windows_once_it_tells_them() {
    let ask = |s: &mut Screen, bytes: &[u8]| {
        s.feed(bytes);
        s.take_events().into_iter().filter_map(|e| if let vt::Event::Reply(r) = e { Some(String::from_utf8(r).unwrap()) } else { None }).collect::<String>()
    };
    // Before a window tells them, nothing: a program goes on as it would.
    let mut s = Screen::new(10, 2);
    assert_eq!(ask(&mut s, b"\x1b]11;?\x07"), "");
    // Then each of the foreground, background and cursor, as xterm answers,
    // ended as the question was.
    s.set_colors(Some(vt::Colors { foreground: [0xe5, 0xe5, 0xea], background: [0x1c, 0x1c, 0x1e], cursor: [0x0a, 0x84, 0xff] }));
    assert_eq!(ask(&mut s, b"\x1b]11;?\x07"), "\x1b]11;rgb:1c1c/1c1c/1e1e\x07");
    assert_eq!(ask(&mut s, b"\x1b]10;?\x1b\\"), "\x1b]10;rgb:e5e5/e5e5/eaea\x1b\\");
    assert_eq!(ask(&mut s, b"\x1b]12;?\x07"), "\x1b]12;rgb:0a0a/8484/ffff\x07");
    // Setting a color is not asking: no answer, nothing changed.
    assert_eq!(ask(&mut s, b"\x1b]11;#ffffff\x07\x1b]11;?\x07"), "\x1b]11;rgb:1c1c/1c1c/1e1e\x07");
    // A snapshot carries them, the one without images too.
    for snapshot in [s.snapshot(), s.snapshot_without_history(), s.snapshot_without_images()] {
        let mut copy = Screen::new(10, 2);
        copy.feed(&snapshot);
        assert_eq!(ask(&mut copy, b"\x1b]10;?\x07"), "\x1b]10;rgb:e5e5/e5e5/eaea\x07");
    }
    // Told none again, none are told.
    s.set_colors(None);
    assert_eq!(ask(&mut s, b"\x1b]11;?\x07"), "");
    // The record a snapshot writes them in: three colors of six digits,
    // or none.
    s.feed(b"\x1b_moonship:colors=010203,0a0b0c,ff00ff\x1b\\");
    assert_eq!(s.colors(), Some(vt::Colors { foreground: [1, 2, 3], background: [10, 11, 12], cursor: [255, 0, 255] }));
    for record in [&b"010203,0a0b0c"[..], b"010203,0a0b0c,ff00ff,000000", b"010203,0a0b0c,ff00fg", b""] {
        s.feed(&[&b"\x1b_moonship:colors="[..], record, b"\x1b\\"].concat());
        assert_eq!(s.colors(), None, "{:?}", String::from_utf8_lossy(record));
    }
}

/// A small deterministic generator (SplitMix64), so that every run of the
/// randomized tests sees the same inputs and a failure can be replayed.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// The seed and number of cases of a randomized test: these, or what
/// MOONSHIP_RANDOM=seed:cases asks for, to search longer or elsewhere.
fn search(seed: u64, cases: usize) -> (u64, usize) {
    match std::env::var("MOONSHIP_RANDOM").ok().as_deref().and_then(|s| s.split_once(':')) {
        Some((seed, cases)) => (seed.parse().expect("a seed"), cases.parse().expect("a number of cases")),
        None => (seed, cases),
    }
}

/// Bytes that make up control sequences and text, chosen so that random
/// strings of them are full of sequences, strings, cut-off characters and
/// controls.
const ALPHABET: &[u8] = b"\x1b\x1b\x1b\x1b[[[]P_^X\\\x07\x18\x1a\r\n\t\x08\x0b\x7f0123456789;;;::?>=< $!\"qmHJKhlrsutcnbgGdefABCDEFIZ@LMPSTX`aw78=>DEMcxyz\xc3\xa9\xe2\x9c\x93\xf0\x9f\x8c\x95";

/// Writes one random piece of a program's output: text, a control, a
/// control sequence, a string, or loose bytes.
fn token(random: &mut Random, out: &mut Vec<u8>) {
    fn pick<'a, T>(random: &mut Random, items: &'a [T]) -> &'a T {
        &items[random.below(items.len())]
    }
    const NUMBERS: [u16; 31] =
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 12, 14, 16, 18, 22, 23, 25, 38, 48, 58, 47, 1000, 1002, 1003, 1004, 1006, 1047, 1049, 2004, 2026, 65535];
    match random.below(11) {
        0 | 1 => {
            for _ in 0..1 + random.below(6) {
                let text = [
                    "a", "b", " ", "\u{e9}", "\u{2713}", "\u{1f315}", "\u{65e5}", "\u{ff21}", "\u{301}", "\u{200d}", "\u{fe0f}",
                    "\u{1f1f9}", "\u{1f3fd}", "\u{600}", "\u{93f}", "\u{915}\u{94d}", "\u{1100}", "\u{1161}", "\u{2764}", "\u{1f468}",
                ];
                out.extend_from_slice(pick(random, &text).as_bytes());
            }
        }
        2 => out.push(*pick(random, b"\r\n\t\x08\x07\x0b\x0c\x0e\x0f\x00\x7f")),
        3 | 4 => {
            out.extend_from_slice(b"\x1b[");
            if random.below(3) == 0 {
                out.push(*pick(random, b"?><="));
            }
            for i in 0..random.below(5) {
                if i > 0 {
                    out.push(*pick(random, b";;;:"));
                }
                if random.below(6) > 0 {
                    out.extend_from_slice(pick(random, &NUMBERS).to_string().as_bytes());
                }
            }
            if random.below(5) == 0 {
                out.push(*pick(random, b" $!\""));
            }
            out.push(*pick(random, b"@ABCDEFGHIJKLMPSTXZ`abcdefghlmnqrstu"));
        }
        5 => {
            let sgr = ["38;5;9", "48:5:200", "38:2::1:2:3", "48;2;9;8;7", "58:2::4:5:6", "4:3", "4:0", "1;2;3;5;7;8;9", "21", "53", "0"];
            out.extend_from_slice(format!("\x1b[{}m", pick(random, &sgr)).as_bytes());
        }
        6 => {
            out.extend_from_slice(b"\x1b]");
            let commands = [
                "0;", "1;", "2;", "2", "7;file:///x", "8;;", "52;c;", "7501;", "133;A", "",
                "7501;state=working:id=a:progress=5", "7501;state=blocked:kind=auth", "7501;state=done:msg=YWI", "7501;state=error:plan=goes-on,9,QQ==", "7501;state=working:starts=1",
                "7501;state=clear", "7501;state=clear:id=a", "7501;?", "10;?", "11;?", "12;?", "11;#fff",
            ];
            out.extend_from_slice(pick(random, &commands).as_bytes());
            for _ in 0..random.below(5) {
                out.extend_from_slice(pick(random, &["t", "\u{e9}", "\u{85}", "\x01", ";"]).as_bytes());
            }
            out.extend_from_slice(pick(random, &[&b"\x07"[..], b"\x1b\\", b"\x18", b""]));
        }
        7 => {
            out.push(0x1b);
            if random.below(4) == 0 {
                out.push(*pick(random, b" #()%"));
            }
            out.push(*pick(random, b"78DEHMcZ=>\\0B"));
        }
        8 => {
            out.extend_from_slice(pick(random, &["\x1bP", "\x1bP1$q", "\x1bP+q", "\x1bPq", "\x1b_G", "\x1b^", "\x1bX", "\x1b_moonship:cell=9x17", "\x1b_moonship:cell=", "\x1b_moonship:colors=a1b2c3,000000,ffffff", "\x1b_moonship:colors="]).as_bytes());
            for _ in 0..random.below(5) {
                out.push(*pick(random, b"am;\x07\x01#"));
            }
            out.extend_from_slice(pick(random, &[&b"\x1b\\"[..], b"\x18", b""]));
        }
        9 => picture(random, out),
        _ => {
            for _ in 0..1 + random.below(4) {
                out.push(*pick(random, ALPHABET));
            }
        }
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..chunk.len() + 1 {
            out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
        }
    }
    out
}

/// Writes a command of the kitty graphics protocol as programs write them,
/// or a record of the kind a snapshot writes: small images, named by id,
/// by number or not at all, sent whole or in chunks, a byte short at
/// times; put, stretched or cut, the cursor moving or not; deleted.
fn picture(random: &mut Random, out: &mut Vec<u8>) {
    fn pick<'a, T>(random: &mut Random, items: &'a [T]) -> &'a T {
        &items[random.below(items.len())]
    }
    let name = *pick(random, &["i=1", "i=2", "I=5", "I=6", "", "i=1,p=3", "I=5,p=4", "i=2,p=3"]);
    let quiet = *pick(random, &["", ",q=1", ",q=2"]);
    let command = match random.below(7) {
        0 | 1 => {
            let action = *pick(random, &["a=t", "a=T", "a=q", "a=T,C=1", "a=T,c=2,r=1"]);
            let (width, height) = (1 + random.below(2), 1 + random.below(2));
            let more = *pick(random, &["", "", ",m=1"]);
            let (format, data) = match random.below(3) {
                0 => ("f=24", vec![b'x'; width * height * 3 - random.below(2)]),
                1 => ("f=32", vec![b'y'; width * height * 4]),
                _ => {
                    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
                    png.extend_from_slice(&(width as u32).to_be_bytes());
                    png.extend_from_slice(&(height as u32).to_be_bytes());
                    ("f=100", png)
                }
            };
            format!("{action},{format},s={width},v={height},{name}{quiet}{more};{}", base64(&data))
        }
        2 => format!("m={}{quiet};{}", random.below(2), base64(&vec![b'z'; random.below(9)])),
        3 => {
            let keys = ["c=1", "r=2", "c=2,r=2", "x=1", "y=1,h=1", "w=1", "X=3,Y=2", "z=-1", "z=2", "C=1", "p=7"];
            let chosen: Vec<&str> = (0..random.below(4)).map(|_| *pick(random, &keys)).collect();
            format!("a=p,{name}{quiet},{}", chosen.join(","))
        }
        4 => {
            let what = *pick(random, &["d=a", "d=A", "d=i", "d=I", "d=n", "d=c", "d=C", "d=p,x=1,y=1", "d=x,x=2", "d=y,y=1", "d=z,z=-1", "d=r,x=1,y=2", "d=R,y=9", "d=F"]);
            format!("a=d,{what},{name}")
        }
        5 => format!("a=f,{name},m={}", random.below(2)),
        _ => {
            let record = match random.below(4) {
                0 => format!("image={},{},0,24,1,1,{},{},3", 1 + random.below(12), random.below(3), random.below(2), random.below(20)),
                1 => format!("data;{}", base64(&vec![b'w'; 1 + random.below(3)])),
                2 => format!("place={},{},{},{},1,1,0,0,1,1,0,0,{},{},{},{}", 1 + random.below(12), random.below(3), random.below(5) as i64 - 2, random.below(6), random.below(2), random.below(2), random.below(3) as i64 - 1, random.below(20)),
                _ => format!("clock={}", random.below(30)),
            };
            out.extend_from_slice(format!("\x1b_moonship:{record}\x1b\\").as_bytes());
            return;
        }
    };
    out.extend_from_slice(format!("\x1b_G{command}\x1b\\").as_bytes());
}

/// A resize before byte `.0` of an input, to `.1` columns and `.2` rows.
type Resize = Option<(usize, u16, u16)>;

/// Whether a snapshot taken after `split` bytes of `bytes` continues
/// exactly like the original, with the screen resized on the way; if not,
/// the first difference.
/// What a snapshot holds: everything, as a Core hands over; all but the
/// history, as a viewer is sent, anew when the screen is resized; or all
/// but the images, as a Keeper is sent, which continues exactly only from
/// a screen holding none.
#[derive(Clone, Copy, PartialEq)]
enum Kept {
    Everything,
    AllButHistory,
    AllButImages,
}

fn continues_exactly(kept: Kept, cols: u16, rows: u16, bytes: &[u8], split: usize, resize: Resize) -> Result<(), String> {
    let take = |s: &Screen| match kept {
        Kept::Everything => s.snapshot(),
        Kept::AllButHistory => s.snapshot_without_history(),
        Kept::AllButImages => s.snapshot_without_images(),
    };
    let mut original = Screen::new(cols, rows);
    // A size of cells, as a window tells it, or none, as before any does;
    // and so the colors.
    original.set_cell_pixels((!cols.is_multiple_of(3)).then_some((6 + cols, 11 + rows)));
    original.set_colors((!rows.is_multiple_of(2)).then_some(vt::Colors { foreground: [cols as u8, 2, 3], background: [4, rows as u8, 6], cursor: [7, 8, 9] }));
    let mut from = 0;
    if let Some((at, cols, rows)) = resize.filter(|&(at, ..)| at <= split) {
        original.feed(&bytes[..at]);
        original.resize(cols, rows);
        from = at;
    }
    original.feed(&bytes[from..split]);
    original.take_events();
    let (cols, rows) = original.size();
    let mut rebuilt = Screen::new(cols, rows);
    rebuilt.feed(&take(&original));
    let events = raised(&mut rebuilt);
    if !events.is_empty() {
        return Err(format!("the snapshot raised {events:?}"));
    }
    // Without its images, a screen that held some has lost what placing
    // them does to the cursor and the rows: its text is the same, and it
    // holds none.
    if kept == Kept::AllButImages && original.snapshot() != original.snapshot_without_images() {
        let text = |s: &Screen| format!("{:?}", (s.rows(), s.history(), s.cursor(), s.modes(), s.title(), s.records()));
        let none = format!("{:?}", pictures(&Screen::new(1, 1)));
        return match (text(&rebuilt) == text(&original), format!("{:?}", pictures(&rebuilt)) == none) {
            (true, true) => Ok(()),
            (false, _) => Err(format!("text: {}, rebuilt {}", text(&original), text(&rebuilt))),
            (_, false) => Err(format!("images kept: {:?}", pictures(&rebuilt))),
        };
    }
    let (mut original_events, mut rebuilt_events) = (Vec::new(), Vec::new());
    let mut from = split;
    if let Some((at, cols, rows)) = resize.filter(|&(at, ..)| at > split) {
        for screen in [&mut original, &mut rebuilt] {
            screen.feed(&bytes[split..at]);
            screen.resize(cols, rows);
        }
        if kept == Kept::AllButHistory {
            // Rows come back from the history it lacks: it starts over.
            original_events.extend(original.take_events());
            rebuilt_events.extend(rebuilt.take_events());
            rebuilt = Screen::new(cols, rows);
            rebuilt.feed(&take(&original));
            let events = raised(&mut rebuilt);
            if !events.is_empty() {
                return Err(format!("the snapshot after the resize raised {events:?}"));
            }
        }
        from = at;
    }
    original.feed(&bytes[from..]);
    rebuilt.feed(&bytes[from..]);
    for screen in [&original, &rebuilt] {
        whole(screen)?;
    }
    let (_, rows) = original.size();
    for row in 0..usize::from(rows) {
        let (a, b) = (texts(&original, original.line(row)), texts(&rebuilt, rebuilt.line(row)));
        if let Some(col) = (0..a.len()).find(|&c| a[c] != b[c]) {
            return Err(format!("row {row} column {col}: {:?}, rebuilt {:?}", a[col], b[col]));
        }
    }
    let history = |s: &Screen| match kept {
        Kept::Everything | Kept::AllButImages => (0..s.history_len()).map(|i| s.history_line(i)).collect::<Vec<_>>(),
        Kept::AllButHistory => Vec::new(),
    };
    let checks = [
        ("history", format!("{:?}", history(&original)), format!("{:?}", history(&rebuilt))),
        ("images", format!("{:?}", pictures(&original)), format!("{:?}", pictures(&rebuilt))),
        ("cursor", format!("{:?}", original.cursor()), format!("{:?}", rebuilt.cursor())),
        ("modes", format!("{:?}", original.modes()), format!("{:?}", rebuilt.modes())),
        ("title", format!("{:?}", original.title()), format!("{:?}", rebuilt.title())),
        ("records", format!("{:?}", original.records()), format!("{:?}", rebuilt.records())),
        ("events", {
            original_events.extend(original.take_events());
            format!("{original_events:?}")
        }, {
            rebuilt_events.extend(rebuilt.take_events());
            format!("{rebuilt_events:?}")
        }),
    ];
    for (what, a, b) in checks {
        if a != b {
            return Err(format!("{what}: {a}, rebuilt {b}"));
        }
    }
    Ok(())
}

/// Whether every wide character of a screen is whole: each first half
/// followed by its second half in the same row, no second half alone, and
/// text in every cell that is not a second half.
fn whole(s: &Screen) -> Result<(), String> {
    let (_, rows) = s.size();
    let lines = (0..usize::from(rows)).map(|r| texts(s, s.line(r))).chain((0..s.history_len()).map(|i| s.history_line(i)));
    for (row, line) in lines.enumerate() {
        for (col, (text, _, width, _)) in line.iter().enumerate() {
            let next = line.get(col + 1).map(|cell| cell.2);
            let before = col.checked_sub(1).map(|c| line[c].2);
            let broken = match width {
                2 => next != Some(0),
                0 => before != Some(2),
                _ => false,
            };
            if broken || (*width > 0) == text.is_empty() {
                return Err(format!("row {row} column {col} is broken: {line:?}"));
            }
        }
    }
    Ok(())
}

/// The shortest input found by removing bytes from `bytes` for which
/// `continues_exactly` still fails, with its cut and resize moved along.
fn shrink(kept: Kept, cols: u16, rows: u16, mut bytes: Vec<u8>, mut split: usize, mut resize: Resize) -> (Vec<u8>, usize, Resize) {
    let moved = |at: usize, i: usize, size: usize| if at >= i + size { at - size } else { at.min(i) };
    let mut size = bytes.len() / 2;
    while size > 0 {
        let mut i = 0;
        while i + size <= bytes.len() {
            let mut shorter = bytes.clone();
            shorter.drain(i..i + size);
            let cut = moved(split, i, size);
            let resized = resize.map(|(at, c, r)| (moved(at, i, size), c, r));
            if continues_exactly(kept, cols, rows, &shorter, cut, resized).is_err() {
                (bytes, split, resize) = (shorter, cut, resized);
            } else {
                i += 1;
            }
        }
        size /= 2;
    }
    (bytes, split, resize)
}

#[test]
fn a_snapshot_of_any_input_continues_exactly_like_the_original() {
    snapshots_continue_exactly(Kept::Everything, 7501, 0);
}

#[test]
fn a_snapshot_without_history_continues_exactly_like_the_original_but_for_the_history() {
    snapshots_continue_exactly(Kept::AllButHistory, 7577, 0);
}

#[test]
fn a_snapshot_without_images_continues_exactly_like_the_original_from_a_screen_holding_none() {
    snapshots_continue_exactly(Kept::AllButImages, 7613, 0);
}

#[test]
fn a_snapshot_of_a_screen_full_of_images_continues_exactly_like_the_original() {
    for (kept, seed) in [(Kept::Everything, 7621), (Kept::AllButHistory, 7639), (Kept::AllButImages, 7643)] {
        snapshots_continue_exactly(kept, seed, 50);
    }
}

/// Searches inputs for a snapshot that does not continue exactly: random
/// pieces of output, `pictures` in a hundred of them commands about images.
fn snapshots_continue_exactly(kept: Kept, seed: u64, pictures: usize) {
    let (seed, cases) = search(seed, 20_000);
    let mut random = Random(seed);
    for case in 0..cases {
        let (cols, rows) = (1 + random.below(12) as u16, 1 + random.below(6) as u16);
        let mut bytes = Vec::new();
        for _ in 0..1 + random.below(24) {
            match random.below(100) < pictures {
                true => picture(&mut random, &mut bytes),
                false => token(&mut random, &mut bytes),
            }
        }
        let split = random.below(bytes.len() + 1);
        let resize = (random.below(2) == 0)
            .then(|| (random.below(bytes.len() + 1), 1 + random.below(12) as u16, 1 + random.below(6) as u16));
        if continues_exactly(kept, cols, rows, &bytes, split, resize).is_err() {
            let (bytes, split, resize) = shrink(kept, cols, rows, bytes, split, resize);
            let error = continues_exactly(kept, cols, rows, &bytes, split, resize).unwrap_err();
            let input = String::from_utf8_lossy(&bytes);
            panic!("seed {seed} case {case}: {cols}x{rows} {input:?} cut after {split}, resize {resize:?}: {error}");
        }
    }
}

#[test]
fn sgr_reads_up_to_32_parameters() {
    use vt::{Attrs, Color, Style, Underline};
    let s = screen(10, 1, b"\x1b[1;2;3;5;7;8;9;53;4:3;38;2;1;2;3;48;2;4;5;6;58:2::7:8:9ma");
    let everything = Style {
        fg: Color::rgb(1, 2, 3),
        bg: Color::rgb(4, 5, 6),
        underline_color: Color::rgb(7, 8, 9),
        underline: Underline::Curly,
        attrs: Attrs::BOLD | Attrs::DIM | Attrs::ITALIC | Attrs::BLINK | Attrs::INVERSE | Attrs::HIDDEN | Attrs::STRIKE | Attrs::OVERLINE,
        ..Style::DEFAULT
    };
    assert_eq!(s.line(0)[0].style, everything);
}

#[test]
fn an_escape_sequence_with_two_intermediates_is_ignored() {
    // Were `ESC SP SP 7` taken for `ESC 7`, `ESC 8` would go back to "ab"'s end.
    let s = screen(5, 2, b"ab\x1b  7\x1b[2;2H\x1b8c");
    assert_eq!(s.rows(), ["cb", ""]);
}

fn report(pairs: &str) -> Vec<u8> {
    format!("\x1b]7501;{pairs}\x1b\\").into_bytes()
}

#[test]
fn a_program_asking_whether_status_reports_are_understood_hears_yes() {
    let mut s = Screen::new(10, 2);
    s.feed(b"\x1b]7501;?\x1b\\");
    assert_eq!(s.take_events(), [vt::Event::Reply(b"\x1b]7501;?\x1b\\".to_vec())]);
    // In the terminator the question came with.
    s.feed(b"\x1b]7501;?\x07");
    assert_eq!(s.take_events(), [vt::Event::Reply(b"\x1b]7501;?\x07".to_vec())]);
}

#[test]
fn each_status_report_replaces_its_record_completely() {
    use vt::{Kind, Record, Status};
    let mut s = Screen::new(10, 2);
    assert_eq!(s.records(), []);
    s.feed(&report("state=working:app=claude-code:progress=40:msg=UmVhZGluZyBmaWxlcw==:title=Rml4IHRoZSBidWc"));
    let working = Record {
        status: Status::Working,
        progress: Some(40),
        app: Some("claude-code".into()),
        title: Some("Fix the bug".into()),
        msg: Some("Reading files".into()),
        ..Record::default()
    };
    assert_eq!(s.records(), [working]);
    s.feed(&report("state=blocked:kind=permission"));
    assert_eq!(s.records(), [Record { status: Status::Blocked, kind: Some(Kind::Permission), ..Record::default() }]);
    for (kind, expected) in [("question", Kind::Question), ("auth", Kind::Auth)] {
        s.feed(&report(&format!("state=blocked:kind={kind}")));
        assert_eq!(s.records()[0].kind, Some(expected));
    }
    for (state, expected) in [("idle", Status::Idle), ("done", Status::Done), ("error", Status::Error)] {
        s.feed(&report(&format!("state={state}")));
        assert_eq!(s.records(), [Record { status: expected, ..Record::default() }]);
    }
}

#[test]
fn status_reports_are_read_as_the_protocol_says() {
    use vt::{Record, Status};
    let status = |pairs: &str| {
        let mut s = Screen::new(10, 2);
        s.feed(&report("state=idle:app=before"));
        s.feed(&report(pairs));
        s.records().to_vec()
    };
    let only = |record: Record| vec![record];
    let before = only(Record { status: Status::Idle, app: Some("before".into()), ..Record::default() });
    let plain = |status| only(Record { status, ..Record::default() });
    // Whitespace around keys and values is removed.
    assert_eq!(status(" state = done : app = pi "), only(Record { status: Status::Done, app: Some("pi".into()), ..Record::default() }));
    // A malformed pair is skipped; the rest still counts.
    assert_eq!(status("state=working:noequals:=x:bad=@:app=codex"), only(Record { status: Status::Working, app: Some("codex".into()), ..Record::default() }));
    // Unknown keys are ignored, and the last of a repeated key wins.
    assert_eq!(status("state=idle:future=1"), plain(Status::Idle));
    assert_eq!(status("state=working:state=done"), plain(Status::Done));
    // A report with no state, or one unknown, is ignored.
    assert_eq!(status("state=sleeping"), before);
    assert_eq!(status("app=x"), before);
    // A kind only with blocked, progress only with working or blocked, and
    // each only when valid.
    assert_eq!(status("state=working:kind=permission"), plain(Status::Working));
    assert_eq!(status("state=blocked:kind=other"), plain(Status::Blocked));
    assert_eq!(status("state=done:progress=50"), plain(Status::Done));
    assert_eq!(status("state=working:progress=101"), plain(Status::Working));
    assert_eq!(status("state=working:progress=x5"), plain(Status::Working));
    assert_eq!(status("state=blocked:progress=0")[0].progress, Some(0));
    assert_eq!(status("state=working:app=a,b"), plain(Status::Working));
    // A plan's stop only with an error, kept as the program said it, and
    // none too long.
    assert_eq!(status("state=error:plan=used-up,9,QQ==")[0].plan.as_deref(), Some("used-up,9,QQ=="));
    assert_eq!(status("state=done:plan=used-up,9,"), plain(Status::Done));
    assert_eq!(status(&format!("state=error:plan={}", "x".repeat(129))), plain(Status::Error));
    // That a program only starts, with nothing else than that it works.
    assert_eq!(status("state=working:starts=1"), only(Record { status: Status::Working, starts: true, ..Record::default() }));
    assert_eq!((status("state=working:starts=yes"), status("state=idle:starts=1")), (plain(Status::Working), plain(Status::Idle)));
    // Text that is not base64, or decodes to a control character, discards
    // the whole report; so does breaking any limit.
    assert_eq!(status("state=error:msg=A"), before);
    assert_eq!(status("state=error:msg=A-B_"), before);
    assert_eq!(status("state=error:msg=YQpi"), before);
    assert_eq!(status("state=error:title=YcKFYg=="), before);
    assert_eq!(status("state=error:msg=eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHg=")[0].msg.as_deref().map(str::len), Some(2048));
    assert_eq!(status("state=error:msg=eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4"), before);
    assert_eq!(status("state=error:title=eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4")[0].title.as_deref().map(str::len), Some(192));
    assert_eq!(status("state=error:title=eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eHh4eA=="), before);
    assert_eq!(status(&format!("state=error:app={}", "a".repeat(32)))[0].app.as_deref().map(str::len), Some(32));
    assert_eq!(status(&format!("state=error:app={}", "a".repeat(33))), before);
    assert_eq!(status("state=error:abcdefghijklmnop=1"), plain(Status::Error));
    assert_eq!(status("state=error:abcdefghijklmnopq=1"), before);
    let padding = |len: usize| format!("state=error:pad={}", "a".repeat(len));
    // The whole sequence, from OSC to ST, at most 4096 bytes.
    let longest = 4096 - report("").len() - padding(0).len();
    assert_eq!(status(&padding(longest)), plain(Status::Error));
    assert_eq!(status(&padding(longest + 1)), before);
}

#[test]
fn records_have_ids_and_clearing_one_clears_those_beneath_it() {
    use vt::Status;
    let mut s = Screen::new(10, 2);
    // The root record has no id; an empty one is not an id.
    s.feed(&report("state=working:id="));
    assert_eq!(s.records(), []);
    for (id, state) in [("", "working"), ("a", "working"), ("a/b", "blocked"), ("ab", "done")] {
        let id = if id.is_empty() { String::new() } else { format!(":id={id}") };
        s.feed(&report(&format!("state={state}{id}")));
    }
    let ids = |s: &Screen| s.records().iter().map(|r| (r.id.clone(), r.status)).collect::<Vec<_>>();
    let all = ids(&s);
    assert_eq!(all, [("".into(), Status::Working), ("a".into(), Status::Working), ("a/b".into(), Status::Blocked), ("ab".into(), Status::Done)]);
    // An invalid id is ignored, never taken for the root.
    let segment = "s".repeat(32);
    let levels = ["s"; 9].join("/");
    let total = [segment.as_str(); 4].join("/") + "/s";
    for id in ["a//b", "/a", "a/", "a,b", &(segment.clone() + "s"), &levels, &total] {
        s.feed(&report(&format!("state=error:id={id}")));
        assert_eq!(ids(&s), all, "{id:?}");
    }
    s.feed(&report(&format!("state=error:id={}", [segment.as_str(); 3].join("/") + "/" + &"s".repeat(29))));
    assert_eq!(s.records().len(), 5, "an id of exactly 128 bytes counts");
    s.feed(&report("state=clear:id=a"));
    assert_eq!(ids(&s)[..2], [("".into(), Status::Working), ("ab".into(), Status::Done)]);
    assert_eq!(s.records_cleared(), 0);
    s.feed(&report("state=clear"));
    assert_eq!((s.records(), s.records_cleared()), (&[][..], 1));
    // Each time every one is forgotten is counted, also where others come
    // in the same breath, so that one can tell it from a change.
    s.feed(&[report("state=working"), report("state=clear"), report("state=working")].concat());
    assert_eq!((s.records().len(), s.records_cleared()), (1, 2));
}

#[test]
fn a_terminal_keeps_64_records_forgetting_the_least_recently_updated() {
    let mut s = Screen::new(10, 2);
    for i in 0..=64 {
        s.feed(&report(&format!("state=working:id=r{i}")));
    }
    let ids = |s: &Screen| s.records().iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&s).len(), 64);
    assert_eq!(ids(&s)[0], "r1");
    s.feed(&report("state=done:id=r1"));
    s.feed(&report("state=working:id=r65"));
    assert_eq!(ids(&s)[0], "r3");
    assert_eq!(ids(&s)[62..], ["r1", "r65"]);
}

#[test]
fn a_new_prompt_or_the_programs_exit_drops_records_of_work_under_way() {
    use vt::Status;
    let fill = |s: &mut Screen| {
        for (id, state) in [("w", "working"), ("b", "blocked"), ("i", "idle"), ("d", "done"), ("e", "error")] {
            s.feed(&report(&format!("state={state}:id={id}")));
        }
    };
    let left = |s: &Screen| s.records().iter().map(|r| r.status).collect::<Vec<_>>();
    let mut s = Screen::new(10, 2);
    fill(&mut s);
    s.feed(b"\x1b]133;B\x07\x1b]133;C\x07");
    assert_eq!(left(&s).len(), 5, "only the start of a prompt counts");
    s.feed(b"\x1b]133;A;cl=m\x07");
    assert_eq!(left(&s), [Status::Done, Status::Error]);
    let mut s = Screen::new(10, 2);
    fill(&mut s);
    s.program_exited();
    assert_eq!(left(&s), [Status::Done, Status::Error]);
}

#[test]
fn feeding_with_replacement_drops_prior_records_only_when_a_report_arrives() {
    use vt::{Record, Status};
    let mut s = Screen::new(10, 2);
    // With nothing held before, a new report keeps itself and reports nothing dropped.
    assert!(!s.feed_replacing_records(&report("state=done:app=claude")));
    let claude = Record { status: Status::Done, app: Some("claude".into()), ..Record::default() };
    assert_eq!(s.records(), std::slice::from_ref(&claude));
    let version = s.records_version();
    // Plain text, a query, a malformed report and a partial sequence keep what was there.
    assert!(!s.feed_replacing_records(b"hello\x1b]7501;?\x1b\\\x1b]7501;state=bogus\x1b\\\x1b]7501;state=work"));
    assert_eq!(s.records(), std::slice::from_ref(&claude));
    assert_eq!(s.records_version(), version);
    // Finishing the report drops the prior root record and keeps only the new non-root one.
    assert!(s.feed_replacing_records(b"ing:id=main:app=codex\x1b\\"));
    let codex = Record { id: "main".into(), status: Status::Working, app: Some("codex".into()), ..Record::default() };
    assert_eq!(s.records(), [codex]);
    // Multiple reports in one chunk all stay; prior records leave.
    let both = [report("state=working:id=a:app=one"), report("state=blocked:id=a/1:kind=question")].concat();
    assert!(s.feed_replacing_records(&both));
    let ids: Vec<&str> = s.records().iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["a", "a/1"]);
    // Clearing an unrelated id still supersedes prior records.
    assert!(s.feed_replacing_records(&report("state=clear:id=other")));
    assert_eq!(s.records(), []);
}

#[test]
fn a_program_that_worked_for_less_than_a_look_is_known_to_have_worked() {
    use vt::Status;
    let mut s = Screen::new(10, 2);
    // It waits, only starts, or something of it works.
    for said in ["state=idle:app=claude", "state=working:app=claude:starts=1", "state=working:id=build", "state=error:app=claude"] {
        s.feed(&report(said));
        assert!(!s.has_worked(), "{said}");
    }
    s.feed(&[report("state=working:app=claude"), report("state=done:app=claude")].concat());
    assert!(s.has_worked() && s.records().last().is_some_and(|record| record.status == Status::Done));
    // Each time it begins to counts once, whatever it says in the middle of it.
    assert_eq!(s.times_worked(), 1);
    s.feed(&[report("state=working:app=claude"), report("state=working:app=claude:msg=VGVzdHM"), report("state=working:id=build")].concat());
    assert_eq!(s.times_worked(), 2);
    s.feed(&[report("state=idle:app=claude"), report("state=working:app=claude")].concat());
    assert_eq!(s.times_worked(), 3);
}

#[test]
fn a_painter_keeps_any_screen_in_step_and_letting_go_leaves_fresh_modes_and_the_other_programs_keyboard_flags() {
    use vt::Painter;
    let (seed, cases) = search(2026, 3_000);
    let mut random = Random(seed);
    for case in 0..cases {
        let (cols, rows) = (1 + random.below(12) as u16, 1 + random.below(6) as u16);
        let mut bytes = Vec::new();
        for _ in 0..1 + random.below(24) {
            token(&mut random, &mut bytes);
        }
        let resize_at = random.below(bytes.len() + 1);
        let new_size = (1 + random.below(12) as u16, 1 + random.below(6) as u16);
        let mut inner = Screen::new(cols, rows);
        // The other terminal, as its own program had set it up.
        let mut outer = Screen::new(cols, rows);
        outer.feed(b"\x1b[>5u\x1b[?2004h");
        let mut painter = Painter::default();
        let input = String::from_utf8_lossy(&bytes).into_owned();
        for (start, end) in [(0, resize_at), (resize_at, bytes.len())] {
            if start == resize_at && start > 0 {
                inner.resize(new_size.0, new_size.1);
                outer.resize(new_size.0, new_size.1);
            }
            for piece in bytes[start..end].chunks(1 + random.below(8)) {
                inner.feed(piece);
                outer.feed(&painter.paint(&inner));
                whole(&inner).unwrap_or_else(|e| panic!("case {case}: {input:?}: {e}"));
                assert_eq!(visible(&outer), visible(&inner), "case {case}: {cols}x{rows} {input:?}, resized at {resize_at} to {new_size:?}");
            }
        }
        // Letting go leaves the modes a terminal starts with, but the
        // keyboard flags its own program pushed come back.
        outer.feed(&painter.release());
        let mut expected = Screen::new(1, 1);
        expected.feed(b"\x1b[>5u");
        let modes = |m: vt::Modes| (m.app_cursor_keys, m.app_keypad, m.bracketed_paste, m.focus_events, m.mouse, m.mouse_format, m.alternate_scroll, m.keyboard, m.cursor_visible, m.cursor_shape, m.cursor_blink, m.reverse_video);
        assert_eq!(modes(outer.modes()), modes(expected.modes()), "case {case}: {input:?}");
    }
}

#[test]
fn a_screen_is_at_least_one_cell_and_at_most_as_large_as_any_display_needs() {
    let s = Screen::new(0, 0);
    assert_eq!(s.size(), (1, 1));
    let mut s = Screen::new(u16::MAX, u16::MAX);
    assert_eq!(s.size(), (vt::MAX_COLS, vt::MAX_ROWS));
    s.resize(0, 7);
    assert_eq!(s.size(), (1, 7));
    s.feed(b"ab\r\nc");
    s.resize(u16::MAX, 0);
    assert_eq!(s.size(), (vt::MAX_COLS, 1));
}

/// A row as each cell's text and width: 2 for the first half of a wide
/// character, 0 for its second half.
fn cells(s: &Screen, row: usize) -> Vec<(String, usize)> {
    s.line(row).iter().map(|cell| (s.text(cell).to_owned(), cell.width())).collect()
}

#[test]
fn a_wide_character_takes_two_cells_and_the_cursor_moves_past_both() {
    let s = screen(6, 2, "a日b".as_bytes());
    assert_eq!(s.rows(), ["a日b", ""]);
    let expected = [("a", 1), ("日", 2), ("", 0), ("b", 1)].map(|(text, width)| (text.to_owned(), width));
    assert_eq!(cells(&s, 0)[..4], expected);
    assert_eq!((s.cursor().row, s.cursor().col), (0, 4));
}

#[test]
fn writing_over_either_half_of_a_wide_character_blanks_the_other_half() {
    assert_eq!(screen(6, 1, "日\x1b[1;2Hx".as_bytes()).rows(), [" x"]);
    assert_eq!(screen(6, 1, "日\x1b[1;1Hy".as_bytes()).rows(), ["y"]);
    // A wide character over the second half of one and the first of another.
    assert_eq!(screen(6, 1, "日本\x1b[1;2H月".as_bytes()).rows(), [" 月"]);
}

#[test]
fn a_wide_character_with_one_column_left_goes_whole_to_the_next_row_or_nowhere() {
    assert_eq!(screen(5, 2, "abcdX\x1b[1;5H日".as_bytes()).rows(), ["abcd", "日"]);
    // Without autowrap it is not printed, and the cursor stays.
    let s = screen(5, 2, "\x1b[?7labcd日".as_bytes());
    assert_eq!(s.rows(), ["abcd", ""]);
    assert_eq!(s.cursor().col, 4);
    // On a screen one column wide it never fits.
    assert_eq!(screen(1, 2, "日a".as_bytes()).rows(), ["a", ""]);
}

#[test]
fn erasing_inserting_deleting_and_resizing_never_leave_half_a_wide_character() {
    // Erasing characters, or the line, from the second half; or the line
    // up to the first half.
    assert_eq!(screen(8, 1, "日本\x1b[1;2H\x1b[X".as_bytes()).rows(), ["  本"]);
    assert_eq!(screen(8, 1, "a日b\x1b[1;3H\x1b[K".as_bytes()).rows(), ["a"]);
    assert_eq!(screen(8, 1, "a日b\x1b[1;2H\x1b[1K".as_bytes()).rows(), ["   b"]);
    // Deleting the second half; inserting inside one, or pushing a first
    // half into the last column, also in insert mode.
    assert_eq!(screen(8, 1, "日本\x1b[1;2H\x1b[P".as_bytes()).rows(), [" 本"]);
    assert_eq!(screen(6, 1, "日\x1b[1;2H\x1b[@".as_bytes()).rows(), [""]);
    assert_eq!(screen(4, 1, "ab日\x1b[1;1H\x1b[@".as_bytes()).rows(), [" ab"]);
    assert_eq!(screen(4, 1, "ab日\x1b[1;1H\x1b[4hx".as_bytes()).rows(), ["xab"]);
    // A narrower screen moves it whole to the next row.
    let mut s = screen(4, 1, "ab日".as_bytes());
    s.resize(3, 1);
    assert_eq!((s.rows(), s.history()), (vec!["日".to_owned()], vec!["ab".to_owned()]));
}

#[test]
fn a_wide_character_is_repeated_whole() {
    assert_eq!(screen(8, 1, "日\x1b[2b".as_bytes()).rows(), ["日日日"]);
}

#[test]
fn text_splits_into_grapheme_clusters_exactly_as_unicodes_own_test_cases_say() {
    let data = include_str!("data/GraphemeBreakTest.txt");
    let version = data.lines().next().and_then(|l| l.strip_prefix("# GraphemeBreakTest-")?.strip_suffix(".txt"));
    assert_eq!(version, Some(vt::UNICODE_VERSION), "the test cases and the tables come from one version of Unicode");
    let stated = data.lines().find_map(|l| l.strip_prefix("# Lines: ")).map(|n| n.parse::<usize>().unwrap());
    let mut cases = 0;
    for line in data.lines() {
        let case = line.split('#').next().unwrap().trim();
        if case.is_empty() {
            continue;
        }
        // "÷ 0020 × 0308 ÷ 0020 ÷": a break where ÷ stands, none where × does.
        let (mut text, mut expected, mut cluster) = (String::new(), Vec::new(), String::new());
        for token in case.split_whitespace() {
            match token {
                "÷" if !cluster.is_empty() => expected.push(std::mem::take(&mut cluster)),
                "÷" | "×" => {}
                hex => {
                    let c = char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap();
                    cluster.push(c);
                    text.push(c);
                }
            }
        }
        assert_eq!(vt::graphemes(&text).collect::<Vec<_>>(), expected, "{line}");
        cases += 1;
    }
    assert_eq!(Some(cases), stated, "every case was read");
}

#[test]
fn a_combining_mark_joins_the_character_before_it_in_its_cell() {
    let s = screen(6, 1, "e\u{301}x".as_bytes());
    let expected = [("e\u{301}", 1), ("x", 1)].map(|(text, width)| (text.to_owned(), width));
    assert_eq!(cells(&s, 0)[..2], expected);
    assert_eq!(s.rows(), ["e\u{301}x"]);
    assert_eq!(s.cursor().col, 2);
}

#[test]
fn an_emoji_sequence_a_flag_a_keycap_or_a_syllable_of_jamo_is_one_cluster_in_one_cell() {
    let wide = [
        "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
        "\u{1f1f9}\u{1f1f7}",
        "\u{1f44d}\u{1f3fd}",
        "\u{261d}\u{1f3fd}",
        "1\u{fe0f}\u{20e3}",
        "\u{2764}\u{fe0f}",
        "\u{1100}\u{1161}\u{11ab}",
    ];
    for text in wide {
        let s = screen(6, 1, format!("{text}x").as_bytes());
        let expected = [(text, 2), ("", 0), ("x", 1)].map(|(text, width)| (text.to_owned(), width));
        assert_eq!(cells(&s, 0)[..3], expected, "{text:?}");
    }
    // A conjunct with its vowel sign, and a number sign over its digit,
    // take one column.
    for text in ["\u{915}\u{94d}\u{937}\u{93f}", "\u{600}1"] {
        let s = screen(6, 1, format!("{text}x").as_bytes());
        let expected = [(text, 1), ("x", 1)].map(|(text, width)| (text.to_owned(), width));
        assert_eq!(cells(&s, 0)[..2], expected, "{text:?}");
    }
}

#[test]
fn a_code_point_that_makes_a_cluster_wide_widens_its_cell_or_moves_it_to_the_next_row() {
    // The next cell becomes its second half, and the cursor moves past it.
    let s = screen(6, 1, "\u{2764}ab\x1b[1;2H\u{fe0f}".as_bytes());
    assert_eq!(cells(&s, 0)[..3], [("\u{2764}\u{fe0f}", 2), ("", 0), ("b", 1)].map(|(t, w)| (t.to_owned(), w)));
    assert_eq!(s.cursor().col, 2);
    // In the last column, it goes whole to the next row; without autowrap,
    // or on a screen one column wide, the code point is not taken.
    assert_eq!(screen(3, 2, "ab\u{1f1f9}\u{1f1f7}".as_bytes()).rows(), ["ab", "\u{1f1f9}\u{1f1f7}"]);
    assert_eq!(screen(3, 2, "\x1b[?7lab\u{2764}\u{fe0f}".as_bytes()).rows(), ["ab\u{2764}", ""]);
    assert_eq!(screen(1, 2, "\u{2764}\u{fe0f}".as_bytes()).rows(), ["\u{2764}", ""]);
}

#[test]
fn a_code_point_that_cannot_join_a_cluster_and_takes_no_column_changes_nothing() {
    // With nothing before it; after a character it does not join.
    assert_eq!(screen(4, 1, "\u{301}a".as_bytes()).rows(), ["a"]);
    assert_eq!(cells(&screen(4, 1, "a\u{200b}\u{301}b".as_bytes()), 0)[..2], [("a\u{301}", 1), ("b", 1)].map(|(t, w)| (t.to_owned(), w)));
    // REP still repeats the character before it.
    assert_eq!(screen(4, 1, "a\u{200b}\x1b[b".as_bytes()).rows(), ["aa"]);
    // A cluster takes at most 32 code points.
    let s = screen(4, 1, format!("a{}", "\u{301}".repeat(40)).as_bytes());
    assert_eq!(s.text(&s.line(0)[0]).chars().count(), 32);
}

#[test]
fn a_cluster_is_repeated_whole() {
    assert_eq!(screen(6, 1, "e\u{301}\x1b[2b".as_bytes()).rows(), ["e\u{301}e\u{301}e\u{301}"]);
}

#[test]
fn a_cluster_goes_on_only_from_the_code_point_just_printed() {
    // A combining mark after an escape sequence still joins the character
    // left of the cursor; a character that takes a column starts a cell.
    let s = screen(4, 1, "e\x1b[31m\u{301}\u{1f1f9}\x1b[m\u{1f1f7}".as_bytes());
    let expected = [("e\u{301}", 1), ("\u{1f1f9}", 1), ("\u{1f1f7}", 1)].map(|(t, w)| (t.to_owned(), w));
    assert_eq!(cells(&s, 0)[..3], expected);
    assert_eq!(s.line(0)[0].style, vt::Style::default());
}

#[test]
fn without_autowrap_a_wide_character_in_the_last_two_columns_leaves_the_cursor_in_the_last() {
    assert_eq!(screen(5, 1, "\x1b[?7labc日x".as_bytes()).rows(), ["abc x"]);
}

#[test]
fn clusters_stay_right_when_the_screen_renumbers_them() {
    use vt::Painter;
    // Clusters in history, on the main screen under the alternate one, and
    // on the alternate screen, which then shows many others in turn.
    let mut s = screen(3, 2, "a\u{301}\u{302}\r\n\r\nb\u{302}\u{303}\x1b[?1049h\x1b[Hc\u{303}\u{304}".as_bytes());
    let mut outer = Screen::new(3, 2);
    let mut painter = Painter::default();
    let marks: Vec<char> = (0x300..0x370).filter_map(char::from_u32).collect();
    let mut n = 0;
    while s.compactions() < 2 {
        let text = format!("\x1b[1;2Hx{}{}", marks[n % marks.len()], marks[n / marks.len() % marks.len()]);
        s.feed(text.as_bytes());
        outer.feed(&painter.paint(&s));
        assert_eq!(visible(&outer), visible(&s), "after {n} clusters");
        whole(&s).unwrap();
        n += 1;
        assert!(n < 1_000_000, "the clusters were never renumbered");
    }
    assert_eq!(s.rows()[0], format!("c\u{303}\u{304}x{}{}", marks[(n - 1) % marks.len()], marks[(n - 1) / marks.len() % marks.len()]));
    s.feed(b"\x1b[?1049l");
    assert_eq!(s.history(), ["a\u{301}\u{302}"]);
    assert_eq!(s.rows()[1], "b\u{302}\u{303}");
}

#[test]
fn a_painter_draws_every_row_anew_after_the_screen_renumbers_its_clusters() {
    use vt::Painter;
    // Clusters on the second row, and one on the first that is painted;
    // then many others there, unpainted, until the screen renumbers them:
    // the cluster that does it may take the number the painted one had.
    let mut s = screen(4, 2, "\x1b[2;1Hq\u{301}\u{302}r\u{301}\u{302}\x1b[1;1Ha\u{301}\u{302}".as_bytes());
    let mut outer = Screen::new(4, 2);
    let mut painter = Painter::default();
    outer.feed(&painter.paint(&s));
    let marks: Vec<char> = (0x300..0x370).filter_map(char::from_u32).collect();
    let before = s.compactions();
    for n in 0.. {
        assert!(n < 1_000_000, "the clusters were never renumbered");
        s.feed(format!("\x1b[1;1Hx{}{}", marks[n % marks.len()], marks[n / marks.len() % marks.len()]).as_bytes());
        if s.compactions() != before {
            break;
        }
    }
    outer.feed(&painter.paint(&s));
    assert_eq!(visible(&outer), visible(&s));
}

#[test]
fn the_text_between_two_cells_ends_each_row_without_its_trailing_blanks() {
    let s = screen(10, 3, b"one two\r\nthree  \r\n\xe6\x97\xa5\xe6\x9c\xac x");
    assert_eq!(s.text_between((0, 4), (1, 9)), "two\nthree");
    assert_eq!(s.text_between((0, 0), (0, 2)), "one");
    // A wide character's two cells give it once.
    assert_eq!(s.text_between((2, 0), (2, 5)), "\u{65e5}\u{672c} x");
    assert_eq!(s.text_between((2, 1), (2, 2)), "\u{672c}", "from its second half, it is not given");
}

#[test]
fn a_word_ends_at_blanks_and_at_brackets_quotes_and_separators() {
    let s = screen(40, 1, b"ls -la /usr/lib (x.txt) 'q' a|b");
    assert_eq!(s.word_at(0, 9), (7, 14), "a path is a word");
    assert_eq!(s.word_at(0, 3), (3, 5));
    assert_eq!(s.word_at(0, 18), (17, 21), "brackets end it");
    assert_eq!(s.word_at(0, 25), (25, 25), "quotes too");
    assert_eq!(s.word_at(0, 28), (28, 28), "and bars");
    assert_eq!(s.word_at(0, 2), (2, 2), "a blank is a word of its own");
}

#[test]
fn rows_scrolled_off_the_top_are_counted_on_either_screen() {
    let mut s = screen(5, 2, b"1\r\n2\r\n3");
    assert_eq!(s.scrolled(), 1);
    s.feed(b"\x1b[?1049h\x1b[Ha\r\nb\r\nc\r\nd");
    assert_eq!(s.scrolled(), 3, "the alternate screen's too, though it keeps no history");
}

#[test]
fn a_screen_keeps_no_more_history_than_it_is_allowed() {
    let mut s = Screen::new(5, 2);
    s.set_history_lines(1);
    s.feed(b"1\r\n2\r\n3\r\n4");
    assert_eq!(s.history(), ["2"]);
    s.set_history_lines(0);
    s.feed(b"\r\n5");
    assert_eq!((s.history().len(), s.rows()), (0, vec!["4".to_string(), "5".to_string()]));
}

#[test]
fn the_history_counts_every_row_that_entered_it_even_those_it_did_not_keep() {
    let mut s = Screen::new(5, 2);
    s.set_history_lines(0);
    s.feed(b"1\r\n2\r\n3\r\n4");
    assert_eq!((s.history_len(), s.history_total(), s.history_start()), (0, 2, 2));
    // Rows a taller screen takes back leave it.
    let mut s = screen(5, 2, b"1\r\n2\r\n3");
    assert_eq!(s.history_total(), 1);
    s.resize(5, 3);
    assert_eq!((s.history_len(), s.history_total()), (0, 0));
    // The alternate screen's rows never enter it.
    s.feed(b"\x1b[?1049h\x1b[Ha\r\nb\r\nc\r\nd");
    assert_eq!(s.history_total(), 0);
}

#[test]
fn a_row_keeps_its_number_on_a_screen_of_another_height() {
    // The number of the first row that says `text`, in the history or not.
    let number = |s: &Screen, text: &str| {
        let rows: Vec<String> = s.history().into_iter().chain(s.rows()).collect();
        s.history_start() + rows.iter().position(|row| row == text).unwrap() as u64
    };
    let mut s = screen(8, 6, b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9");
    let before: Vec<u64> = ["1", "4", "7", "9"].iter().map(|text| number(&s, text)).collect();
    for rows in [3, 9, 1, 12, 6] {
        s.resize(8, rows);
        assert_eq!(["1", "4", "7", "9"].iter().map(|text| number(&s, text)).collect::<Vec<_>>(), before, "{rows} rows");
    }
    // The cursor above the last row, as after a program that drew under it.
    s.feed(b"\x1b[2;1H");
    s.resize(8, 4);
    assert_eq!(number(&s, "4"), before[1]);
}

#[test]
fn a_character_is_as_wide_as_its_cells_whichever_is_asked() {
    let s = screen(6, 1, "a梨b😀".as_bytes());
    assert_eq!((0..6).map(|col| s.character_at(0, col)).collect::<Vec<_>>(), [(0, 0), (1, 2), (1, 2), (3, 3), (4, 5), (4, 5)]);
    assert_eq!(s.character_at(9, 9), (4, 5));
}

#[test]
fn a_viewport_shows_the_rows_from_any_row_of_the_history_on() {
    let mut s = screen(6, 3, b"\x1b[31m1\x1b[0m\r\n2\r\n3\r\n4\r\n5");
    assert_eq!((s.history_start(), s.history_total()), (0, 2));
    let view = |s: &Screen, top: u64| {
        let (cols, rows) = s.size();
        let mut v = Screen::new(cols, rows);
        v.feed(&s.viewport(top));
        v
    };
    assert_eq!(view(&s, 0).rows(), ["1", "2", "3"]);
    assert_eq!(view(&s, 1).rows(), ["2", "3", "4"]);
    assert_eq!(view(&s, 2).rows(), ["3", "4", "5"]);
    assert_eq!(view(&s, 0).line(0)[0].style, s.history_line(0)[0].1, "with its styles");
    assert!(!view(&s, 0).modes().cursor_visible, "without the cursor");
    // Rows the history no longer keeps are blank, and so are rows past the
    // screen's.
    s.set_history_lines(1);
    assert_eq!(s.history_start(), 1);
    assert_eq!(view(&s, 0).rows(), ["", "2", "3"]);
    assert_eq!(view(&s, 4).rows(), ["5", "", ""]);
}

#[test]
fn the_rows_of_a_screen_are_drawn_without_its_links_and_all_else() {
    let mut s = screen(12, 4, b"before\x1b[?1049h\x1b[?1000h\x1b]2;a title\x07");
    s.feed("\x1b[1;1H\x1b]8;;https://example.com/long\x1b\\\x1b[31;1mred\x1b]8;;\x1b\\ \x1b[0m梨 end".as_bytes());
    s.feed(b"\x1b[4;3H\x1b[42m  \x1b[0m");
    let bytes = s.drawn();
    assert!(!bytes.windows(7).any(|part| part == b"example") && !bytes.windows(5).any(|part| part == b"title"));
    let mut again = Screen::new(12, 4);
    again.feed(&bytes);
    assert_eq!(again.rows(), s.rows());
    assert_eq!(again.rows(), ["red 梨 end", "", "", ""]);
    let look = |s: &Screen, row: usize| s.line(row).iter().map(|cell| cell.style.unlinked()).collect::<Vec<_>>();
    assert!((0..4).all(|row| look(&again, row) == look(&s, row)), "a ground without words, too");
    assert!(!again.modes().alt_screen && again.modes().mouse == vt::MouseTracking::None && !again.modes().cursor_visible);
}

#[test]
fn frames_that_erase_the_whole_screen_first_are_counted_as_they_end() {
    let mut s = screen(10, 3, b"\x1b[2J");
    assert_eq!(s.anew(), 0, "outside of any frame");
    s.feed(b"\x1b[?2026h\x1b[2");
    s.feed(b"J\x1b[Hone");
    assert_eq!(s.anew(), 0, "it is not whole yet");
    s.feed(b"\x1b[?2026l");
    assert_eq!(s.anew(), 1);
    s.feed(b"\x1b[?2026h\x1b[Htwo\x1b[?2026l\x1b[?2026l");
    assert_eq!(s.anew(), 1, "one that only goes on");
}

#[test]
fn a_screen_rebuilt_from_a_snapshot_numbers_its_history_as_the_original_did() {
    let mut original = screen(5, 2, b"");
    original.set_history_lines(3);
    for n in 1..=9 {
        original.feed(format!("{n}\r\n").as_bytes());
    }
    // Rows 1 to 8 entered the history, which kept the last three.
    assert_eq!((original.history_start(), original.history_total()), (5, 8));
    let mut rebuilt = Screen::new(5, 2);
    rebuilt.feed(&original.snapshot());
    rebuilt.number_history_from(original.history_start());
    assert_eq!((rebuilt.history_start(), rebuilt.history_total()), (5, 8));
    assert_eq!(rebuilt.viewport(6), original.viewport(6));
    // And it goes on counting from there.
    rebuilt.feed(b"x\r\n");
    assert_eq!(rebuilt.history_total(), 9);
}

#[test]
fn the_history_keeps_its_rows_in_at_most_so_many_bytes() {
    let row = vt::HISTORY_ROW_BYTES;
    let mut s = Screen::new(5, 2);
    // A row takes the bytes that draw it, here its text alone, and those
    // that keep it. "111", "22" and "3" fit in 6 bytes and three rows'; with
    // "4444" the oldest must go.
    s.set_history_bytes(8 + 3 * row);
    s.feed(b"111\r\n22\r\n3\r\n4444\r\n5\r\n6");
    assert_eq!(s.history(), ["22", "3", "4444"]);
    // A row larger than the bound alone, its color and all (16 bytes), is
    // not kept, and neither is any other; every row is counted all the same.
    s.set_history_bytes(15 + row);
    s.feed(b"\r\n\x1b[31m77777\x1b[0m\r\n8\r\n");
    assert_eq!((s.history(), s.history_total()), (Vec::<String>::new(), 7));
    s.feed(b"9\r\nx\r\n");
    assert_eq!(s.history(), ["8", "9"]);
    // A smaller bound forgets the oldest at once.
    s.set_history_bytes(1 + row);
    assert_eq!(s.history(), ["9"]);
}

#[test]
fn a_rebuilt_screen_that_keeps_fewer_rows_numbers_them_as_the_original_did() {
    let mut original = Screen::new(5, 2);
    for n in 1..=9 {
        original.feed(format!("{n}\r\n").as_bytes());
    }
    assert_eq!((original.history_start(), original.history_total()), (0, 8));
    // Rows 1 to 8 come in the snapshot; the rebuilt screen keeps three.
    let mut rebuilt = Screen::new(5, 2);
    rebuilt.set_history_bytes(3 * (1 + vt::HISTORY_ROW_BYTES));
    rebuilt.feed(&original.snapshot());
    rebuilt.number_history_from(original.history_start());
    assert_eq!((rebuilt.history(), rebuilt.history_start(), rebuilt.history_total()), (vec!["6".to_owned(), "7".to_owned(), "8".to_owned()], 5, 8));
    assert_eq!(rebuilt.viewport(5), original.viewport(5));
}

#[test]
fn rows_a_taller_screen_takes_back_keep_their_long_clusters_however_many_there_are() {
    // A cluster too long for its cell is kept aside by a number; once there
    // are thousands, the numbers are given anew. Rows that come back from
    // the history take theirs on the way, four thousand here: the numbers
    // are given anew partway through a row of 50.
    let cluster = |i: u32| {
        let base = char::from(b'a' + (i % 26) as u8);
        [base, char::from_u32(0x300 + i / 26 % 112).unwrap(), char::from_u32(0x316 + i / 2912).unwrap()].iter().collect::<String>()
    };
    let rows: Vec<String> = (0..100).map(|row| (0..50).map(|col| cluster(row * 50 + col)).collect()).collect();
    let mut s = Screen::new(50, 2);
    s.feed(rows.join("\r\n").as_bytes());
    assert_eq!(s.history_len(), 98);
    s.resize(50, 100);
    assert_eq!(s.rows(), rows);
}

/// Output as a shell's commands write it: lines of text, some longer
/// than the screen is wide, in colors, with wide characters and clusters,
/// as many as fill the screen and more.
fn lines(random: &mut Random, rows: u16) -> Vec<u8> {
    let mut out = Vec::new();
    for line in 0..usize::from(rows) + random.below(8) {
        if line > 0 {
            out.extend_from_slice(b"\r\n");
        }
        for _ in 0..random.below(5) {
            match random.below(6) {
                // No background: a line wrapped by a pen with one ends in
                // blanks of that color, which a screen too short to show
                // them below the cursor loses.
                0 => out.extend_from_slice(["\x1b[31m", "\x1b[1;7m", "\x1b[0m", "\x1b[4:3;38:2::1:2:3m"][random.below(4)].as_bytes()),
                1 => out.extend_from_slice(["\u{65e5}\u{672c}", "\u{1f315}", "e\u{301}", "\u{1f468}\u{200d}\u{1f469}", "\u{ff21}x"][random.below(5)].as_bytes()),
                _ => out.extend(std::iter::repeat_n(b"abcdefghij"[random.below(10)], 1 + random.below(14))),
            }
        }
    }
    out
}

#[test]
fn a_narrower_screen_forgets_no_line_of_its_history() {
    // The history keeps lines, however many rows autowrap makes of them:
    // five lines here, of a row each, then of two.
    let mut s = Screen::new(20, 2);
    s.set_history_lines(5);
    for n in 0..7 {
        s.feed(format!("{n}{}\r\n", "x".repeat(19)).as_bytes());
    }
    let before = s.history();
    assert_eq!(before.len(), 5);
    s.resize(10, 2);
    // The five lines in ten rows, then the first of the screen's line,
    // which wraps too, above the cursor's row.
    assert_eq!((s.history_len(), s.history()[0].as_str()), (11, "1xxxxxxxxx"), "{:?}", s.history());
    s.resize(20, 2);
    assert_eq!(s.history(), before);
}

#[test]
fn lines_wrapped_in_color_keep_their_colors_however_wide_the_screen() {
    // A row scrolled in by wrapping takes the pen's background, as do the
    // blanks after the line's last cluster: the line's own, at any width
    // where they fit below the cursor (at two columns they take five rows).
    let bytes = "\x1b[44maaaaaaaaa\r\nffffffffffffhh\x1b[31mfffffffffffff\r\n\x1b[1;44miiiiiiiddddddddddd\r\neeeeeeeeeeeeecccccccccccccc";
    let mut s = Screen::new(12, 3);
    s.feed(bytes.as_bytes());
    let before = format!("{:#?}", observe(&s));
    for narrower in [5, 7, 9] {
        s.resize(narrower, 3);
        s.resize(12, 3);
        assert_eq!(format!("{:#?}", observe(&s)), before, "through {narrower}");
    }
}

#[test]
fn a_shorter_screen_keeps_the_cursors_row() {
    // Rows above the cursor go into history first; then the rows below it
    // that do not fit go.
    let mut s = screen(5, 3, b"a\r\nb\r\nc\x1b[2;1H");
    s.resize(5, 1);
    assert_eq!((s.rows(), s.history(), s.cursor()), (vec!["b".to_owned()], vec!["a".to_owned()], vt::Cursor { row: 0, col: 0 }));
}

#[test]
fn a_history_of_no_lines_keeps_no_row() {
    // Not even a row that goes on in the screen's.
    let mut s = Screen::new(3, 1);
    s.feed(b"abcdefg");
    assert_eq!((s.history_len(), s.history_wrapped(0)), (2, true));
    s.set_history_lines(0);
    assert_eq!(s.history_len(), 0);
}

#[test]
fn the_cursor_keeps_its_place_past_its_lines_text_and_on_a_wide_characters_second_half() {
    use vt::Cursor;
    // Six columns from the start of a line of three: past its text, as a
    // prompt leaves it.
    let mut s = screen(10, 2, b"abc   ");
    s.resize(5, 2);
    assert_eq!(s.cursor(), Cursor { row: 1, col: 1 });
    s.resize(10, 2);
    assert_eq!(s.cursor(), Cursor { row: 0, col: 6 });
    // On the second half of a wide character.
    let mut s = screen(10, 1, "ab日\x08".as_bytes());
    s.resize(9, 1);
    assert_eq!(s.cursor(), Cursor { row: 0, col: 3 });
}

#[test]
fn a_row_goes_on_in_the_next_only_where_autowrap_took_its_text_on_the_main_screen() {
    let wraps = |s: &Screen| (0..usize::from(s.size().1)).map(|r| s.line(r).last().unwrap().wrapped()).collect::<Vec<_>>();
    assert_eq!(wraps(&screen(3, 3, b"abcdef")), [true, false, false]);
    // Not below the scroll region, where wrapping stays on the last row.
    assert_eq!(wraps(&screen(3, 3, b"\x1b[1;2r\x1b[3;1Habcd")), [false; 3]);
    // Nor on the alternate screen, which a resize cuts.
    assert_eq!(wraps(&screen(3, 3, b"\x1b[?1049habcdef")), [false; 3]);
    // A blank that ends a row before a narrow cluster is text.
    let mut s = screen(5, 2, b"abcd ef");
    s.resize(7, 2);
    assert_eq!(s.rows(), ["abcd ef", ""]);
}

#[test]
fn a_row_no_longer_goes_on_once_the_row_it_went_on_in_moves_away() {
    let wraps = |bytes: &[u8]| {
        let s = screen(3, 3, bytes);
        (0..3).map(|r| s.line(r).last().unwrap().wrapped()).collect::<Vec<_>>()
    };
    // Its next scrolled down off the screen (the row before it goes on in
    // it still); a row inserted after it; the row after it deleted; its
    // next scrolled up out of a region below it; and a row pulled up from a
    // region whose bottom went on below it.
    assert_eq!(wraps(b"abcdefghi\x1b[T"), [false, true, false]);
    assert_eq!(wraps(b"abcdef\x1b[2;1H\x1b[L"), [false; 3]);
    assert_eq!(wraps(b"abcdef\x1b[2;1H\x1b[M"), [false; 3]);
    assert_eq!(wraps(b"abcdef\x1b[2;3r\x1b[3;1H\n"), [false; 3]);
    assert_eq!(wraps(b"\x1b[2;1Habcdef\x1b[1;2r\x1b[1;1H\x1b[M"), [false; 3]);
}

#[test]
fn a_link_marks_the_text_printed_while_it_is_set() {
    let mut s = Screen::new(10, 2);
    s.feed(b"a\x1b]8;;https://example.com/x\x1b\\link\x1b]8;;\x1b\\b\x1b]8;id=1;https://example.com/a;b\x07c");
    let links: Vec<_> = s.line(0).iter().map(|cell| s.link(cell).map(str::to_owned)).collect();
    let x = Some("https://example.com/x".to_owned());
    assert_eq!(links[..7], [None, x.clone(), x.clone(), x.clone(), x, None, Some("https://example.com/a;b".to_owned())]);
    // Erasing leaves none; the history's text is the text alone, the
    // links a snapshot carries for it apart.
    s.feed(b"\x1b[1;7H\x1b[K");
    assert_eq!(s.line(0)[6..].iter().map(|cell| s.link(cell)).collect::<Vec<_>>(), [None; 4]);
    s.feed(b"\r\n\r\n");
    assert_eq!(s.history(), ["alinkb"]);
    assert_eq!(s.history_line(0)[1].3.as_deref(), Some("https://example.com/x"));
    // A link that is no URI, or longer than any, is none.
    s.feed(b"\x1b]8;;not a uri\x1b\\d\x1b]8;;\x1b\\");
    assert_eq!(s.link(&s.line(1)[0]), None);
    let longest = "h".repeat(vt::LINK_MAX);
    s.feed(format!("\x1b]8;;{longest}\x1b\\e\x1b]8;;{longest}h\x1b\\f").as_bytes());
    assert_eq!((s.link(&s.line(1)[1]), s.link(&s.line(1)[2])), (Some(longest.as_str()), None));
}

#[test]
fn links_stay_right_when_the_screen_numbers_them_anew() {
    // A thousand links, a row each, on a screen of four rows: those no row
    // shows are forgotten, the rest numbered anew; and the pen's own, a
    // link still open, and the one DECSC saved, are kept too.
    let mut s = Screen::new(12, 4);
    s.feed(b"\x1b]8;;https://example.com/saved\x1b\\\x1b7");
    for n in 0..1000 {
        s.feed(format!("\x1b]8;;https://example.com/{n}\x1b\\{n}\r\n").as_bytes());
    }
    s.feed(b"\x1b]8;;https://example.com/open\x1b\\o");
    assert!(s.compactions() > 0);
    let links: Vec<_> = (0..4).map(|r| s.link(&s.line(r)[0]).map(str::to_owned)).collect();
    let link = |n: &str| Some(format!("https://example.com/{n}"));
    assert_eq!(links, [link("997"), link("998"), link("999"), link("open")]);
    s.feed(b"p\x1b8q");
    assert_eq!((s.link(&s.line(3)[1]), s.link(&s.line(0)[0])), (link("open").as_deref(), link("saved").as_deref()));
}

#[test]
fn links_held_while_the_screen_numbers_them_anew_are_kept() {
    let link = |n: &str| Some(format!("https://example.com/{n}"));
    // The pen's link, as rows that each bring a link of their own come
    // back from the history.
    let mut s = Screen::new(12, 1);
    for n in 0..300 {
        s.feed(format!("\x1b]8;;https://example.com/{n}\x1b\\{n}\r\n").as_bytes());
    }
    s.feed(b"\x1b]8;;https://example.com/pen\x1b\\");
    let before = s.compactions();
    s.resize(12, 302);
    assert!(s.compactions() > before);
    s.feed(b"p");
    let cursor = s.cursor();
    assert_eq!(s.link(&s.line(cursor.row)[cursor.col - 1]).map(str::to_owned), link("pen"));
    // The main screen's saved pen, as the alternate screen fills with links.
    let mut s = Screen::new(12, 4);
    s.feed(b"\x1b]8;;https://example.com/saved\x1b\\\x1b[?1049h");
    for n in 0..1000 {
        s.feed(format!("\x1b]8;;https://example.com/{n}\x1b\\{n}\r\n").as_bytes());
    }
    s.feed(b"\x1b[?1049lq");
    assert_eq!(s.link(&s.line(0)[0]).map(str::to_owned), link("saved"));
    // A link set again is the same link: nothing to number anew.
    let mut s = Screen::new(12, 4);
    for _ in 0..1000 {
        s.feed(b"\x1b]8;;https://example.com/same\x1b\\x");
    }
    assert_eq!(s.compactions(), 0);
}

#[test]
fn a_screen_made_narrower_and_as_wide_again_shows_what_it_showed() {
    let (seed, cases) = search(7504, 3000);
    let mut random = Random(seed);
    for case in 0..cases {
        let (cols, rows) = (3 + random.below(10) as u16, 1 + random.below(5) as u16);
        let bytes = lines(&mut random, rows);
        let mut s = Screen::new(cols, rows);
        s.feed(&bytes);
        let before = format!("{:#?}", observe(&s));
        let narrower = 2 + random.below(usize::from(cols) - 2) as u16;
        s.resize(narrower, rows);
        s.resize(cols, rows);
        let after = format!("{:#?}", observe(&s));
        assert!(after == before, "case {case}, {cols}x{rows} through {narrower}: {:?}\nbefore {before}\nafter {after}", String::from_utf8_lossy(&bytes));
    }
}

/// What a row shows: each cell's text, style, width and link.
type Shown = Vec<(String, vt::Style, usize, Option<String>)>;

/// What a blank cell shows: a screen adds them on growing wider, and puts
/// one where it cuts a wide character in half.
fn blank() -> (String, vt::Style, usize, Option<String>) {
    (" ".to_owned(), vt::Style::DEFAULT, 1, None)
}

#[test]
fn the_history_keeps_every_row_exactly_as_the_screen_showed_it() {
    let (seed, cases) = search(7502, 3000);
    let mut random = Random(seed);
    for case in 0..cases {
        let (cols, rows) = (1 + random.below(12) as u16, 1 + random.below(5) as u16);
        let kept = 1 + random.below(8);
        let mut s = Screen::new(cols, rows);
        s.set_history_lines(kept);
        let mut fed = Vec::new();
        for step in 0..1 + random.below(6) {
            // Anything; then the main screen, the whole of it scrolling.
            let mut bytes = Vec::new();
            for _ in 0..random.below(30) {
                text_or_token(&mut random, &mut bytes);
            }
            bytes.extend_from_slice(b"\x18\x1b[?1049l\x1b[r");
            s.feed(&bytes);
            fed.extend_from_slice(&bytes);
            let (cols, rows) = (usize::from(s.size().0), usize::from(s.size().1));
            // Each row with whether it goes on in the next.
            let shown: Vec<(Shown, bool)> = (0..rows).map(|r| (texts(&s, s.line(r)), s.line(r).last().is_some_and(vt::Cell::wrapped))).collect();
            let history: Vec<(Shown, bool)> = (0..s.history_len()).map(|i| (s.history_line(i), s.history_wrapped(i))).collect();
            // The newest rows of at most `kept` lines: a row that goes on in
            // the next ends none.
            let newest = |rows: Vec<(Shown, bool)>| {
                let (mut ends, mut first) = (rows.iter().filter(|row| !row.1).count(), 0);
                while ends > kept {
                    ends -= usize::from(!rows[first].1);
                    first += 1;
                }
                rows[first..].to_vec()
            };
            // A narrower or wider screen lays its lines out anew: see the
            // tests of reflow.
            let (what, expected, screen) = match random.below(3) {
                0 => {
                    // Each row scrolled off enters it as shown.
                    s.feed(format!("\x1b[{rows}S").as_bytes());
                    ("scrolled off", newest([&history[..], &shown[..]].concat()), None)
                }
                1 => {
                    // The newest rows come back above the screen as they were.
                    let more = 1 + random.below(4);
                    s.resize(cols as u16, (rows + more) as u16);
                    let back = more.min(history.len());
                    let (left, came) = history.split_at(history.len() - back);
                    let shown: Vec<Shown> = came.iter().chain(&shown).map(|row| row.0.clone()).collect();
                    let screen = [&shown[..], &vec![vec![blank(); cols]; more - back][..]].concat();
                    ("taller", left.to_vec(), Some(screen))
                }
                _ => {
                    // With the cursor on the last row, the top rows enter it
                    // as shown.
                    s.feed(format!("\x1b[{rows};1H").as_bytes());
                    let fewer = random.below(rows);
                    s.resize(cols as u16, (rows - fewer) as u16);
                    ("shorter", newest([&history[..], &shown[..fewer]].concat()), None)
                }
            };
            let said = || format!("case {case} step {step}, {cols}x{rows} {what}: {:?}", String::from_utf8_lossy(&fed));
            let now: Vec<(Shown, bool)> = (0..s.history_len()).map(|i| (s.history_line(i), s.history_wrapped(i))).collect();
            assert_eq!(now, expected, "history, {}", said());
            let text = |row: &(Shown, bool)| row.0.iter().map(|cell| cell.0.as_str()).collect::<String>().trim_end().to_owned();
            assert_eq!(s.history(), expected.iter().map(text).collect::<Vec<_>>(), "history's text, {}", said());
            if let Some(screen) = screen {
                let now: Vec<Shown> = (0..usize::from(s.size().1)).map(|r| texts(&s, s.line(r))).collect();
                assert_eq!(now, screen, "screen, {}", said());
            }
        }
    }
}

#[test]
fn a_url_in_the_text_is_found_where_the_pointer_is() {
    let url = |bytes: &[u8], cols: u16, (row, col): (usize, usize)| {
        let s = screen(cols, 4, bytes);
        s.url_at(row, col)
    };
    let found = |text: &str, first, last| Some(vt::Url { text: text.to_owned(), first, last });
    // Without the full stop after it; at any of its cells.
    let line = b"see https://example.com/a?b=1&c. ok";
    assert_eq!(url(line, 40, (0, 4)), found("https://example.com/a?b=1&c", (0, 4), (0, 30)));
    assert_eq!(url(line, 40, (0, 30)), found("https://example.com/a?b=1&c", (0, 4), (0, 30)));
    assert_eq!(url(line, 40, (0, 31)), None);
    assert_eq!(url(line, 40, (0, 3)), None);
    // Its own brackets kept, the ones around it not.
    assert_eq!(url(b"(http://example.com/x_(y)) [http://a.b/]", 60, (0, 3)), found("http://example.com/x_(y)", (0, 1), (0, 24)));
    assert_eq!(url(b"(http://example.com/x_(y)) [http://a.b/]", 60, (0, 30)), found("http://a.b/", (0, 28), (0, 38)));
    // Nor the angle brackets mail and markup put around it; after wide
    // characters.
    assert_eq!(url("日本 <https://example.com/x> ok".as_bytes(), 60, (0, 9)), found("https://example.com/x", (0, 6), (0, 26)));
    // Wrapped onto the next rows, it is one.
    assert_eq!(url(b"go https://example.com/a/long/path now", 10, (2, 1)), found("https://example.com/a/long/path", (0, 3), (3, 3)));
    // No other scheme, none glued to a word, none without a host.
    for line in [&b"ftp://example.com"[..], b"xhttps://example.com", b"https://", b"https:// x"] {
        assert_eq!(url(line, 40, (0, 2)), None, "{:?}", String::from_utf8_lossy(line));
    }
}

#[test]
fn what_may_name_a_file_is_found_around_the_pointer() {
    let names = |line: &str, word: &str| {
        let s = screen(90, 3, line.as_bytes());
        let col = line[..line.find(word).unwrap()].chars().count();
        s.names_at(0, col).into_iter().map(|name| name.text).collect::<Vec<_>>()
    };
    let has = |line: &str, word: &str, name: &str| assert!(names(line, word).iter().any(|one| one == name), "{line:?} at {word:?}: {:?}", names(line, word));
    // As agents, compilers and shells write them.
    has("\u{23fa} Read(src/shot.png)", "shot", "src/shot.png");
    has("Update(app/(auth)/page.tsx)", "page", "app/(auth)/page.tsx");
    has("see `docs/a guide.md`, please.", "guide", "docs/a guide.md");
    has("It is in src/main.rs.", "main", "src/main.rs");
    has("  --> src/main.rs:42:7", "main", "src/main.rs:42:7");
    has("src/main.rs:42:let x = 1;", "main", "src/main.rs:42");
    has("src/main.rs:fn main() {", "main", "src/main.rs");
    has("  \u{2514} ~/Desktop/Screenshot 2026-12-26 at 01.20.33.png", "at 01", "~/Desktop/Screenshot 2026-12-26 at 01.20.33.png");
    has("\u{2502} /tmp/a b.png   12 KB \u{2502}", "a b", "/tmp/a b.png");
    has("open /tmp/login\\ \\(1\\).png now", "login", "/tmp/login (1).png");
    has("wrote çizim.png", "izim", "çizim.png");
    // Nothing where no name is: a word, a number, an address, a blank.
    for (line, word) in [("the tests pass", "tests"), ("version 0.43.0 is", "0.43"), ("https://example.com/a.png", "a.png"), ("a / b", "/"), ("one two", " two")] {
        assert_eq!(names(line, word), [""; 0], "{line:?}");
    }
    // Its cells are its own, over the end of a row too.
    let s = screen(10, 3, b"in src/window/links.rs, line 2");
    let found = s.names_at(1, 0).pop().unwrap();
    assert_eq!((found.text.as_str(), found.first, found.last), ("src/window/links.rs", (0, 3), (2, 1)));
}

#[test]
fn a_wrapped_line_copies_and_scrolls_back_as_one_line() {
    // A line of 23 columns on a screen of 10: "see a url" ends the first
    // row with a space, the URL goes on in the next.
    let mut s = Screen::new(10, 4);
    s.feed(b"see a url https://e.com/x/y\r\nnext");
    assert_eq!(s.rows(), ["see a url", "https://e.", "com/x/y", "next"]);
    // Copied, it is one line: the space where it wrapped kept, no line
    // break but where the line ended.
    assert_eq!(s.text_between((0, 0), (3, 3)), "see a url https://e.com/x/y\nnext");
    // A wide character that went whole to the next row leaves no blank.
    let wide = screen(5, 2, "abcd日本".as_bytes());
    assert_eq!(wide.text_between((0, 0), (1, 3)), "abcd日本");
    // Scrolled back to, the history shows the line as one too: the URL is
    // found whole, and copies whole.
    s.feed(b"\r\n1\r\n2\r\n3\r\n4");
    let mut back = Screen::new(10, 4);
    back.feed(&s.viewport(0));
    assert_eq!(back.rows(), ["see a url", "https://e.", "com/x/y", "next"]);
    let found = back.url_at(2, 1).map(|url| url.text);
    assert_eq!(found.as_deref(), Some("https://e.com/x/y"));
    assert_eq!(back.text_between((0, 0), (2, 6)), "see a url https://e.com/x/y");
}

#[test]
fn a_soft_reset_puts_the_modes_back_and_leaves_the_text_and_the_cursor() {
    // As `tput init` sends it (DECSTR): hidden cursor, insert mode, no
    // wrapping, origin mode, application keys and keypad, a red pen, DEC's
    // special graphics, margins, a saved cursor; then the reset.
    let mut s = screen(10, 3, b"\x1b[31mab\x1b[?25l\x1b[4h\x1b[?7l\x1b[?1h\x1b=\x1b(0\x1b[2;3r\x1b[?6h\x1b[2;4H\x1b7\x1b[1;2H\x1b[!p");
    assert_eq!(s.modes(), Screen::new(10, 3).modes());
    // The cursor where origin mode put it, on the margins' first row.
    assert_eq!((s.rows(), s.cursor()), (vec!["ab".to_owned(), String::new(), String::new()], vt::Cursor { row: 1, col: 1 }));
    // Printing now replaces, in a plain pen, ASCII; restoring a cursor saved
    // before goes home; no margins: a line feed on the last row scrolls the
    // whole screen.
    s.feed(b"q\x1b8x\x1b[3;1H\n");
    assert_eq!((s.rows(), s.history()), (vec![" q".to_owned(), String::new(), String::new()], vec!["xb".to_owned()]));
    assert_eq!(s.line(0)[1].style, vt::Style::DEFAULT);
}

#[test]
fn a_full_reset_clears_the_screen_and_its_modes_and_keeps_the_history_and_title() {
    // As `reset` sends it: the screen as new, but for what scrolled off it
    // and what the program told of itself.
    let mut s = Screen::new(10, 3);
    s.feed(b"\x1b]2;title\x07one\r\ntwo\r\nthree\r\nfour\x1b[?25l\x1b[?1049halt\x1b[2;3r\x1b[4h\x1b[31m\x1b7");
    let history = s.history();
    s.feed(b"\x1bc");
    assert_eq!((s.rows(), s.cursor(), s.history(), s.title()), (vec![String::new(); 3], vt::Cursor { row: 0, col: 0 }, history, "title"));
    assert_eq!(s.modes(), Screen::new(10, 3).modes());
    // A plain pen, no margins, the main screen: a line feed at the bottom
    // scrolls the whole screen into the history; restoring a cursor never
    // saved goes home.
    s.feed(b"x\x1b[3;1H\ny\x1b8");
    assert_eq!((s.line(2)[0].style, s.rows(), s.history().last().map(String::as_str), s.cursor()), (vt::Style::DEFAULT, vec![String::new(), String::new(), "y".to_owned()], Some("x"), vt::Cursor { row: 0, col: 0 }));
}

#[test]
fn a_program_asks_the_size_of_the_screen_and_its_cells() {
    let replies = |s: &mut Screen, query: &[u8]| {
        s.feed(query);
        s.take_events().into_iter().filter_map(|event| if let vt::Event::Reply(bytes) = event { Some(String::from_utf8(bytes).unwrap()) } else { None }).collect::<String>()
    };
    let mut s = Screen::new(80, 24);
    // In characters, always; in pixels, only once the window that shows
    // the screen has told the size of its cells: never a guess.
    assert_eq!(replies(&mut s, b"\x1b[18t\x1b[14t\x1b[16t"), "\x1b[8;24;80t");
    s.set_cell_pixels(Some((14, 31)));
    assert_eq!(replies(&mut s, b"\x1b[18t\x1b[14t\x1b[16t"), "\x1b[8;24;80t\x1b[4;744;1120t\x1b[6;31;14t");
    s.resize(100, 30);
    assert_eq!(replies(&mut s, b"\x1b[14t"), "\x1b[4;930;1400t");
    s.set_cell_pixels(None);
    assert_eq!(replies(&mut s, b"\x1b[16t"), "");
}

#[test]
fn a_program_sets_the_clipboard_but_never_reads_it() {
    let events = |bytes: &[u8]| {
        let mut s = Screen::new(10, 2);
        s.feed(bytes);
        s.take_events()
    };
    let set = |text: &str| vec![vt::Event::Clipboard(text.to_owned())];
    // OSC 52, its text in base64, for the clipboard or any other selection.
    assert_eq!(events(b"\x1b]52;c;aGVsbG8gd29ybGQ=\x07"), set("hello world"));
    assert_eq!(events(b"\x1b]52;;w6l0w6k=\x1b\\"), set("\u{e9}t\u{e9}"));
    assert_eq!(events(b"\x1b]52;p;YQ\x07"), set("a"));
    assert_eq!(events(b"\x1b]52;c;Pj4+Pz8/\x07"), set(">>>???"));
    // Asked for, it answers nothing; text that is no base64, or no UTF-8,
    // sets nothing; nor does none.
    for bytes in [&b"\x1b]52;c;?\x07"[..], b"\x1b]52;c;a$b=\x07", b"\x1b]52;c;YWJjZ\x07", b"\x1b]52;c;/w==\x07", b"\x1b]52;c;\x07", b"\x1b]52;c\x07"] {
        assert_eq!(events(bytes), [], "{bytes:?}");
    }
}

#[test]
fn every_title_a_program_sets_is_told_though_another_follows_at_once() {
    let mut s = Screen::new(20, 4);
    s.feed(b"\x1b]0;orbit\x07words\x1b]2;fix the tests | orbit\x1b\\");
    assert_eq!(s.take_events(), ["orbit", "fix the tests | orbit"].map(|title| vt::Event::Title(title.to_owned())));
}

/// The notifications a program asks for when fed `bytes`.
fn notifications(bytes: &[u8]) -> Vec<String> {
    let mut s = Screen::new(80, 24);
    s.feed(bytes);
    s.take_events()
        .into_iter()
        .filter_map(|event| match event {
            vt::Event::Notification(text) => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn a_program_asks_for_a_notification_in_any_of_three_ways() {
    // iTerm2's: anything but ConEmu's commands, as Ghostty reads them.
    assert_eq!(notifications(b"\x1b]9;Approve rm -rf build?\x07"), ["Approve rm -rf build?"]);
    assert_eq!(notifications(b"\x1b]9;1a\x1b\\\x1b]9;4\x07\x1b]9;10;4\x07"), ["1a", "4", "10;4"]);
    for conemu in [&b"4;1;50"[..], b"4;0", b"9;/tmp", b"1;100", b"3;title", b"2;box", b"12", b"5", b"10", b"10;1"] {
        assert_eq!(notifications(&[b"\x1b]9;", conemu, b"\x07"].concat()), [] as [String; 0], "{}", String::from_utf8_lossy(conemu));
    }
    // rxvt's notify extension: a title, then a body that may hold semicolons.
    assert_eq!(notifications(b"\x1b]777;notify;Codex;Turn complete\x1b\\"), ["Codex: Turn complete"]);
    assert_eq!(notifications(b"\x1b]777;notify;T;a;b\x07\x1b]777;notify;;Body\x07\x1b]777;notify;Title;\x07"), ["T: a;b", "Body", "Title"]);
    assert_eq!(notifications(b"\x1b]777;notify;T\x07\x1b]777;other;T;B\x07\x1b]777;notify\x07"), [] as [String; 0]);
    // kitty's: shown once done, its title and body in chunks, perhaps base64.
    assert_eq!(notifications(b"\x1b]99;;Hello world\x1b\\"), ["Hello world"]);
    assert_eq!(notifications(b"\x1b]99;i=1:d=0;Hello\x1b\\\x1b]99;i=1:p=body;This is cool\x1b\\"), ["Hello: This is cool"]);
    assert_eq!(notifications(b"\x1b]99;i=1:d=0;Hel\x1b\\\x1b]99;i=1:d=0;lo\x1b\\\x1b]99;i=1;\x1b\\"), ["Hello"]);
    assert_eq!(notifications(b"\x1b]99;e=1;SGVsbG8=\x1b\\\x1b]99;p=body;Just a body\x1b\\"), ["Hello", "Just a body"]);
    for other in [&b"i=1:p=close;"[..], b"i=1:p=?;", b"i=1:p=alive;", b"p=icon:e=1;AAAA", b";", b"i=1:p=buttons;Yes"] {
        assert_eq!(notifications(&[b"\x1b]99;", other, b"\x1b\\"].concat()), [] as [String; 0], "{}", String::from_utf8_lossy(other));
    }
}

#[test]
fn a_notification_is_checked_as_a_reported_message_is() {
    // Valid UTF-8 without control characters, at most 2048 bytes.
    assert_eq!(notifications("\x1b]9;ünïcødé ✓\x07".as_bytes()), ["ünïcødé ✓"]);
    assert_eq!(notifications(b"\x1b]9;\xff\xfe\x07"), [] as [String; 0]);
    assert_eq!(notifications(b"\x1b]99;e=1;YQli\x1b\\"), [] as [String; 0], "a tab, once decoded");
    assert_eq!(notifications(format!("\x1b]9;{}\x07", "x".repeat(2048)).as_bytes()).len(), 1);
    assert_eq!(notifications(format!("\x1b]9;{}\x07", "x".repeat(2049)).as_bytes()), [] as [String; 0]);
    // A bell ending a notification rings nothing.
    let mut s = Screen::new(80, 24);
    s.feed(b"\x1b]9;done\x07");
    assert_eq!(s.take_events(), [vt::Event::Notification("done".into())]);
}

/// What programs reported of how to resume them when fed `bytes`.
fn resume_reports(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut s = Screen::new(80, 24);
    s.feed(bytes);
    s.take_events().into_iter().filter_map(|event| if let vt::Event::Resume(body) = event { Some(body) } else { None }).collect()
}

#[test]
fn a_report_of_how_to_resume_a_program_is_heard_as_it_was_sent() {
    // Its body, exactly as sent and ended either way: whether it is any
    // good is the Core's to tell (the Program Resume Protocol's vector).
    let body = &b"pid=74877:time=1795543200:clear=1:mac=c30603369f98fef581a4098be889175b0c74f0641e49f8b25f4326cb38f97c93"[..];
    assert_eq!(resume_reports(&[b"\x1b]7577;", body, b"\x1b\\"].concat()), [body]);
    assert_eq!(resume_reports(&[b"\x1b]7577;", body, b"\x07"].concat()), [body]);
    // The reserved body is none, and so is one longer than any program
    // needs: eight times what the protocol has every terminal take.
    let none: [Vec<u8>; 0] = [];
    assert_eq!(resume_reports(b"\x1b]7577;?\x07"), none);
    assert_eq!(resume_reports(format!("\x1b]7577;{}\x07", "a".repeat(vt::RESUME_MAX)).as_bytes()).len(), 1);
    assert_eq!(resume_reports(format!("\x1b]7577;{}\x07", "a".repeat(vt::RESUME_MAX + 1)).as_bytes()), none);
    // Nothing is drawn, and the bell that ends it rings nothing.
    let mut s = Screen::new(80, 24);
    s.feed(b"\x1b]7577;x\x07");
    assert_eq!(s.take_events(), [vt::Event::Resume(b"x".to_vec())]);
    assert_eq!(s.rows()[0], "");
}

/// Writes a random piece of output as most of it is: printable ASCII, a
/// line's end, or a mode that changes how text is placed; else any token.
fn text_or_token(random: &mut Random, out: &mut Vec<u8>) {
    match random.below(8) {
        0..=2 => {
            for _ in 0..1 + random.below(30) {
                out.push(b' ' + random.below(95) as u8);
            }
        }
        3 => out.extend_from_slice(b"\r\n"),
        4 => {
            // And a cluster filled to the brim by repeating a Prepend
            // character, which holds on to what follows and takes no more.
            let modes = ["\x1b[4h", "\x1b[4l", "\x1b[?7l", "\x1b[?7h", "\x1b[?6h", "\x1b[?6l", "\x1b[2;3r", "\x1b[r", "\x1b[3b", "\x1b[1;31m", "\x1b[0m", "\u{600}\x1b[40b"];
            out.extend_from_slice(modes[random.below(modes.len())].as_bytes());
        }
        _ => token(random, out),
    }
}

#[test]
fn the_screen_is_the_same_however_its_output_is_split() {
    let (seed, cases) = search(7501, 20_000);
    let mut random = Random(seed);
    for case in 0..cases {
        let (cols, rows) = (1 + random.below(12) as u16, 1 + random.below(5) as u16);
        let mut bytes = Vec::new();
        for _ in 0..random.below(40) {
            text_or_token(&mut random, &mut bytes);
        }
        let mut whole = Screen::new(cols, rows);
        whole.feed(&bytes);
        let events = whole.take_events();
        // In pieces of any length, as a terminal reads them; and a byte at
        // a time.
        let mut pieces = Screen::new(cols, rows);
        let mut at = 0;
        while at < bytes.len() {
            let n = (1 + random.below(9)).min(bytes.len() - at);
            pieces.feed(&bytes[at..at + n]);
            at += n;
        }
        let mut bytewise = Screen::new(cols, rows);
        for &byte in &bytes {
            bytewise.feed(&[byte]);
        }
        for (how, mut other) in [("in pieces", pieces), ("a byte at a time", bytewise)] {
            let said = || format!("case {case}, {cols}x{rows}, {how}: {:?}", String::from_utf8_lossy(&bytes));
            assert_eq!(other.snapshot(), whole.snapshot(), "{}", said());
            assert_eq!(other.history(), whole.history(), "{}", said());
            assert_eq!(other.take_events(), events, "{}", said());
        }
    }
}

/// Writes lines as `cat` of a file prints them, plain text ending in
/// CR LF (some as wide as the screen, some wider, some empty, some ending
/// in spaces), and now and then anything else: what changes where text
/// goes or how (margins ending above the bottom row with the cursor on it,
/// the alternate screen, insert mode, no autowrap, DEC's graphics, a pen,
/// a link, the cursor saved and put back, a character repeated), or any
/// token at all.
fn flood(random: &mut Random, cols: u16, rows: u16, out: &mut Vec<u8>) {
    for _ in 0..random.below(40) {
        match random.below(14) {
            0 => token(random, out),
            1 => text_or_token(random, out),
            2 | 3 => {
                let states = [
                    format!("\x1b[1;{}r\x1b[{rows};1H", 1 + random.below(usize::from(rows))),
                    format!("\x1b[r\x1b[{rows};1H"),
                    "\x1b[?1049h".into(),
                    "\x1b[?1049l".into(),
                    "\x1b[?47h".into(),
                    "\x1b[?47l".into(),
                    "\x1b[4h".into(),
                    "\x1b[4l".into(),
                    "\x1b[?7l".into(),
                    "\x1b[?7h".into(),
                    "\x1b(0".into(),
                    "\x1b(B".into(),
                    "\x0e".into(),
                    "\x0f".into(),
                    "\x1b[41m".into(),
                    "\x1b[0m".into(),
                    "\x1b]8;;https://example.com\x1b\\".into(),
                    "\x1b]8;;\x1b\\".into(),
                    "\x1b7".into(),
                    "\x1b8".into(),
                    "\x1b[2b".into(),
                    " \x1b[?7l\r".into(),
                ];
                out.extend_from_slice(states[random.below(states.len())].as_bytes());
            }
            4 | 5 => {
                let tokens = [
                    "a", " ", "  ", "Ü", "→", "├─┤", "語", "🇹🇷", "👩🏽‍💻", "e\u{301}", "\u{fe0f}", "\u{600}", "\u{200d}",
                    "\u{1100}", "\u{1161}", "\u{11a8}", "\u{301}", "\u{200b}", "\u{7f}", "\u{915}\u{94d}\u{937}",
                ];
                for _ in 0..1 + random.below(usize::from(cols)) {
                    out.extend_from_slice(tokens[random.below(tokens.len())].as_bytes());
                }
                out.extend_from_slice(b"\r\n");
            }
            6 | 7 => {
                let pieces = [
                    " ", "  ", "✓", "語", "├", "ş", "a", "e\u{301}", "\x1b[0m", "\x1b[m", "\x1b[1m", "\x1b[7m", "\x1b[31m",
                    "\x1b[48;5;219m", "\x1b[4:3;58:2::9:40:255m", "\x1b[38;2;0;255;10m", "\x1b[1;3;4;5;7;8;9;53;97;106m",
                ];
                for _ in 0..1 + random.below(10) {
                    out.extend_from_slice(pieces[random.below(pieces.len())].as_bytes());
                }
                out.extend_from_slice(b"\x1b[0m\r\n");
            }
            _ => {
                let cols = usize::from(cols);
                let width = match random.below(4) {
                    0 => cols,
                    1 => cols + 1 + random.below(3),
                    2 => 0,
                    _ => random.below(cols + 1),
                };
                for _ in 0..width {
                    out.push(b' ' + random.below(95) as u8);
                }
                if random.below(4) == 0 {
                    out.extend_from_slice(b"  ");
                }
                out.extend_from_slice(b"\r\n");
            }
        }
    }
}

#[test]
fn a_flood_of_lines_leaves_the_screen_and_history_as_lines_printed_one_by_one_do() {
    let (seed, cases) = search(7505, 20_000);
    let mut random = Random(seed);
    for case in 0..cases {
        let (cols, rows) = (1 + random.below(12) as u16, 1 + random.below(5) as u16);
        // No history, as the App's screens; two rows; or as many as come.
        let kept = random.below(3);
        let mut bytes = Vec::new();
        flood(&mut random, cols, rows, &mut bytes);
        let made = || {
            let mut s = Screen::new(cols, rows);
            match kept {
                0 => s.set_history_lines(0),
                1 => s.set_history_lines(2),
                _ => {}
            }
            s
        };
        let mut whole = made();
        whole.feed(&bytes);
        let mut bytewise = made();
        for &byte in &bytes {
            bytewise.feed(&[byte]);
        }
        let said = || format!("case {case}, {cols}x{rows}, history {kept}: {:?}", String::from_utf8_lossy(&bytes));
        assert_eq!(bytewise.snapshot(), whole.snapshot(), "{}", said());
        assert_eq!(bytewise.history(), whole.history(), "{}", said());
        let counts = |s: &Screen| (s.scrolled(), s.history_total(), s.history_start(), s.history_len());
        assert_eq!(counts(&bytewise), counts(&whole), "{}", said());
        assert_eq!(bytewise.take_events(), whole.take_events(), "{}", said());
    }
}

#[test]
fn lines_printed_many_at_a_time_forget_the_character_before_them_as_one_at_a_time_do() {
    // One column without autowrap: the cursor stays on the space it
    // printed, and a delete keeps it the character a mark taking no column
    // would join; a line's carriage return ends that, however many lines
    // come at once.
    let bytes = "\r\n\x1b[?7l \x7fa\r\nb\r\n\u{301}".as_bytes();
    let mut whole = Screen::new(1, 2);
    whole.feed(bytes);
    let mut bytewise = Screen::new(1, 2);
    for &byte in bytes {
        bytewise.feed(&[byte]);
    }
    assert_eq!(whole.snapshot(), bytewise.snapshot());
    assert_eq!(whole.rows(), ["b", ""]);
}

#[test]
fn a_styled_line_keeps_the_canonical_sgr_and_only_colored_trailing_spaces() {
    // The foreground fills the first 16 parameters. The background and
    // underline start a new SGR, with the color space still omitted.
    let bytes = b"\x1b[1;2;3;5;7;8;9;53;4:3;38;2;0;127;255;48;5;203;58:2::9:10:100mA  \x1b[m   \r\n";
    let encoded = b"\x1b[0;1;2;3;5;7;8;9;53;4:3;38;2;0;127;255m\x1b[48;5;203;58:2::9:10:100mA  \x1b[0m\r\n";
    let mut s = screen(10, 1, bytes);
    assert!(s.snapshot().starts_with(encoded));
    s.set_history_bytes(encoded.len() - 2 + vt::HISTORY_ROW_BYTES);
    assert_eq!(s.history_len(), 1);
    s.set_history_bytes(encoded.len() - 3 + vt::HISTORY_ROW_BYTES);
    assert_eq!(s.history_len(), 0);
    // A setting whose last parameter would be the seventeenth starts a new
    // SGR too: a terminal that reads sixteen would lose the color's index.
    let bytes = b"\x1b[1;2;3;5;7;8;9;53;4:3;38;5;100;48;5;203mA\x1b[m\r\n";
    let encoded = b"\x1b[0;1;2;3;5;7;8;9;53;4:3;38;5;100m\x1b[48;5;203mA\x1b[0m\r\n";
    let s = screen(10, 1, bytes);
    assert!(s.snapshot().starts_with(encoded), "{}", s.snapshot().escape_ascii());
    assert_eq!(screen(10, 1, &s.snapshot()).snapshot(), s.snapshot());
}

#[test]
fn wrapped_ascii_keeps_spaces_pending_wrap_and_reflow_at_every_read_boundary() {
    for (cols, rows, keep) in [(1, 1, 5), (3, 3, 2), (9, 4, 0), (99, 5, 40)] {
        let full = format!("{} ", "x".repeat(cols - 1));
        let bytes = format!(
            "\x1b[{rows}H{}\r\n{}q\u{301}語\r\n{full}\u{301}\x1b[6n\r\n\
             \x1b[?7l{}{full}\r\n\x1b[?7h\x1b[4h{}a\r\n\x1b[4l{}",
            full.repeat(3), full.repeat(6), full, full.repeat(2), full.repeat(4),
        );
        let feed = |split: Option<usize>| {
            let mut s = Screen::new(cols as u16, rows);
            s.set_history_lines(keep);
            s.set_history_bytes(12 * (cols + vt::HISTORY_ROW_BYTES));
            if let Some(at) = split {
                s.feed(&bytes.as_bytes()[..at]);
                s.feed(&bytes.as_bytes()[at..]);
            } else {
                for byte in bytes.as_bytes() {
                    s.feed(std::slice::from_ref(byte));
                }
            }
            let before = (s.snapshot(), s.history(), s.scrolled(), s.history_total(), s.take_events());
            s.feed(b"Z\x1b[6n");
            s.resize(7, 6);
            (before, s.snapshot(), s.take_events())
        };
        let bytewise = feed(None);
        for at in 0..=bytes.len() {
            assert_eq!(feed(Some(at)), bytewise, "{cols}x{rows}, split at {at}");
        }
    }
}

#[test]
fn utf8_lines_keep_their_cells_history_and_events_at_every_read_boundary() {
    let mut bytes = "İzmir   \r\n語字 ──\r\n  #️⃣\r\ne\u{301} 👩🏽‍💻 🇹🇷\r\n".repeat(3).into_bytes();
    bytes.extend_from_slice("\x1b[31m✓\x1b[m ├  \r\nab\x1b[44m  \x1b[0m  \r\n".repeat(4).as_bytes());
    bytes.extend_from_slice(b"\x1b[31m\x1b[1mX\x1b[0m\x1b[32m\x1b[m\r\n\x1b[6n\x1b[0m\r\n");
    bytes.extend_from_slice("ü\u{600} \r\n\u{301}ä\r\n中\u{200b}文\r\n".as_bytes());
    bytes.extend_from_slice(format!("x{}\r\n", "\u{301}".repeat(vt::CLUSTER_MAX)).as_bytes());
    // Overlong encodings, a surrogate, bad continuations and a truncated
    // sequence must still go through the parser, even inside a plain line.
    bytes.extend_from_slice(b"\xc0\xaf\xe0\x84\x80\xed\xa0\x80\r\n\xc3x\xe2\x7f\x80\xe2\x94\r\n");
    bytes.extend_from_slice("\x1b[1;32m│語│\x1b[0m\u{301}\x1b[6n\r\n─日──\x1b[2b".as_bytes());
    for (cols, rows, keep) in [(8, 1, 100), (9, 3, 12), (80, 4, 100), (10, 3, 0)] {
        let feed = |split: Option<usize>| {
            let mut s = Screen::new(cols, rows);
            s.set_history_lines(keep);
            if let Some(at) = split {
                s.feed(&bytes[..at]);
                s.feed(&bytes[at..]);
            } else {
                for &byte in &bytes {
                    s.feed(&[byte]);
                }
            }
            let before = (s.snapshot(), s.take_events(), s.scrolled(), s.history_total());
            s.resize(5, 6);
            (before, s.snapshot())
        };
        let bytewise = feed(None);
        for at in 0..=bytes.len() {
            assert_eq!(feed(Some(at)), bytewise, "{cols}x{rows}, split at {at}");
        }
    }
}

#[test]
fn a_mark_that_begins_a_read_joins_the_space_before_it_in_a_screens_only_column() {
    // One column and no autowrap: after a space the cursor is still in
    // that column, on a row that looks blank, and the space can yet be
    // joined. What the next read begins with is no line of its own.
    for mark in ['\u{93e}', '\u{903}', '\u{e33}'] {
        let mut s = screen(1, 3, b"\x1b[?7l\x1b[3;1H");
        s.feed(b" ");
        s.feed(format!("{mark}\r\nx\r\ny\r\nz\r\n").as_bytes());
        let mut bytewise = Screen::new(1, 3);
        for &byte in format!("\x1b[?7l\x1b[3;1H {mark}\r\nx\r\ny\r\nz\r\n").as_bytes() {
            bytewise.feed(&[byte]);
        }
        assert_eq!(observe(&s), observe(&bytewise), "U+{:04X}", mark as u32);
        assert_eq!(s.snapshot(), bytewise.snapshot(), "U+{:04X}", mark as u32);
        assert_eq!(s.all_text(), format!("\n\n {mark}\nx\ny\nz"), "U+{:04X}", mark as u32);
    }
}

#[test]
fn reading_or_editing_complete_lines_before_they_scroll_keeps_the_right_bytes() {
    let lines = [
        "zero  \r\n",
        "İzmir ── 日本語  \r\n",
        "\x1b[31m✓\x1b[m \x1b[44m   \x1b[0m \r\n",
        "a\u{301} 👩🏽‍💻 🇹🇷  \r\n",
        "spaces       \r\n",
    ];
    for read in [false, true] {
        for edit in ["", "\x1b[2;3Hnew", "\x1b[3;2H\x1b[2P", "\x1b[4;4H\x1b[1K", "\x1b[1;4r\x1b[S\x1b[r"] {
            let mut s = Screen::new(20, 6);
            let mut bytewise = Screen::new(20, 6);
            let feed = |s: &mut Screen, bytewise: &mut Screen, text: &str| {
                s.feed(text.as_bytes());
                for byte in text.as_bytes() {
                    bytewise.feed(std::slice::from_ref(byte));
                }
            };
            feed(&mut s, &mut bytewise, "\x1b[6H");
            for line in lines {
                feed(&mut s, &mut bytewise, line);
                if read {
                    assert_eq!(visible(&s), visible(&bytewise));
                }
            }
            feed(&mut s, &mut bytewise, edit);
            feed(&mut s, &mut bytewise, "\x1b[6Hlast\r\nnext\r\n");
            feed(&mut s, &mut bytewise, "a\r\nb\r\nc\r\nd\r\ne\r\n");
            assert_eq!(s.snapshot(), bytewise.snapshot(), "read={read}, edit={edit:?}");
            for screen in [&mut s, &mut bytewise] {
                screen.resize(9, 12);
            }
            assert_eq!(s.snapshot(), bytewise.snapshot());
        }
    }
}

#[test]
fn cluster_numbers_can_change_in_the_middle_of_a_complete_line() {
    // One long cluster then pairs, so renumbering falls between the
    // two in a pair. Some earlier rows already have cells, others don't.
    let mut s = screen(12, 5, "\x1b[5Hz\u{301}\u{302}\r\n".as_bytes());
    s.set_history_lines(3);
    let mut last = std::collections::VecDeque::new();
    for i in 0..2200 {
        let a = char::from_u32(0x300 + i % 100).unwrap();
        let b = char::from_u32(0x300 + i / 100).unwrap();
        let text = format!("傳a{a}{b} e\u{301} b{a}{b}");
        s.feed(format!("{text}\r\n").as_bytes());
        last.push_back(text);
        if last.len() > 4 {
            last.pop_front();
        }
        if i % 2 == 0 {
            let _ = s.line(3);
        }
        if s.compactions() > 0 {
            assert_eq!(s.rows()[..4], *last.make_contiguous());
            return;
        }
    }
    panic!("the clusters were never renumbered");
}

#[test]
fn text_that_is_not_utf_8_goes_through_as_fast_as_any() {
    // A binary file printed to the terminal: bytes no UTF-8 sequence
    // starts with, and sequences cut short, 256 KiB of each.
    let inputs: [Vec<u8>; 3] = [vec![0xff; 256 << 10], b"\xe2\x94".repeat(128 << 10), b"\xe2\x94\x80\xff".repeat(64 << 10)];
    for bytes in inputs {
        let feed = || {
            let started = std::time::Instant::now();
            Screen::new(80, 24).feed(&bytes);
            started.elapsed()
        };
        // A busy computer makes some of them long: one is quick then.
        let quick = std::time::Duration::from_secs(2);
        let took: Vec<_> = (0..6).map(|_| feed()).take_while(|took| *took >= quick).collect();
        assert!(took.len() < 6, "{took:?} for {:02x?}", &bytes[..4]);
        let mut bytewise = Screen::new(80, 24);
        for &byte in &bytes[..4096] {
            bytewise.feed(&[byte]);
        }
        let mut start = Screen::new(80, 24);
        start.feed(&bytes[..4096]);
        assert_eq!(start.snapshot(), bytewise.snapshot(), "{:02x?}", &bytes[..4]);
    }
}

#[test]
fn a_code_point_takes_its_own_width_whatever_came_before_it() {
    let width = |c: u32| char::from_u32(c).map(|c| vt::cluster_width(c.encode_utf8(&mut [0; 4])));
    for c in 1..0x11_0000 {
        let alone = (width(u32::from(b'a')), width(c)).1;
        let after = (width(c - 1), width(c)).1;
        assert_eq!(after, alone, "U+{c:04X} after U+{:04X}", c - 1);
    }
}

#[test]
fn a_snapshot_rebuilds_every_long_cluster_however_many_there_are() {
    // A cluster too long to sit in its cell is kept aside, by a number:
    // a hundred and twenty of them, each a letter and two marks.
    let mut original = Screen::new(40, 4);
    let mut written = String::new();
    for i in 0..120u32 {
        let base = char::from(b'a' + (i % 26) as u8);
        let mark = char::from_u32(0x300 + i / 26).unwrap();
        written.extend([base, mark, '\u{301}']);
    }
    original.feed(written.as_bytes());
    let mut rebuilt = Screen::new(40, 4);
    rebuilt.feed(&original.snapshot());
    assert_eq!(rebuilt.rows(), original.rows());
    assert_eq!(rebuilt.rows().concat(), written);
}

/// Text is found alike on the screen, from its cells, and in the history,
/// from the bytes it keeps a row as: each place found on the screen is
/// found again, by the same numbers, once its rows have scrolled off.
#[test]
fn text_is_found_alike_on_the_screen_and_in_the_history() {
    const PIECES: [&str; 24] = [
        "a", "b", "ab", "A", "B", "I", "ı", "İ", "i", "日", "本", "e\u{301}", " ", "  ", "\t", "\r\n", "\x1b[1m", "\x1b[0m", "\x1b[41m",
        "\x1b]8;;http://a\x1b\\", "\x1b]8;;\x1b\\", "\x1b[K", "\x1b[3G", "\x1b[2C",
    ];
    const NEEDLES: [&str; 16] = ["a", "b", "ab", "ba", "A", "AB", "i", "ı", "I", "日", "本", "日本", "e\u{301}", "a b", "b  a", "b日"];
    let (seed, cases) = search(11, 3000);
    let mut random = Random(seed);
    for case in 0..cases {
        let (cols, rows) = (3 + random.below(10) as u16, 2 + random.below(5) as u16);
        let mut s = Screen::new(cols, rows);
        let text: String = (0..random.below(120)).map(|_| PIECES[random.below(PIECES.len())]).collect();
        s.feed(text.as_bytes());
        let end = s.history_total() + u64::from(rows);
        let froms: Vec<(u64, usize)> = (0..4).map(|_| (random.below(end as usize + 1) as u64, random.below(usize::from(cols)))).chain([(0, 0), (end, 0)]).collect();
        let finds = |s: &Screen| -> Vec<vt::FindCount> {
            let each = NEEDLES.iter().flat_map(|needle| froms.iter().flat_map(move |&from| [true, false].map(|back| (needle, from, back))));
            each.map(|(needle, from, back)| {
                let counted = s.find_count(needle, from, back);
                assert_eq!(counted.found, s.find(needle, from, back), "case {case}: {needle:?} {from:?} {back}");
                counted
            })
            .collect()
        };
        let (on_screen, all) = (finds(&s), s.all_text());
        // Stepping backwards from the end visits every counted match 1..=total.
        for needle in NEEDLES {
            let mut cursor = (end, 0);
            let mut visited = Vec::new();
            while let Some(hit) = s.find(needle, cursor, true) {
                visited.push(hit);
                cursor = hit.first;
            }
            let total = visited.len() as u32;
            for (i, &hit) in visited.iter().enumerate() {
                let from = if i == 0 { (end, 0) } else { visited[i - 1].first };
                assert_eq!(s.find_count(needle, from, true), vt::FindCount { found: Some(hit), index: i as u32 + 1, total }, "case {case}: {needle:?}");
            }
            assert_eq!(s.find_count(needle, cursor, true), vt::FindCount { found: None, index: 0, total }, "case {case}: {needle:?}");
        }
        s.feed(format!("\x1b[{rows};1H{}", "\n".repeat(usize::from(rows))).as_bytes());
        assert_eq!(s.history_total(), end, "case {case}");
        assert_eq!(finds(&s), on_screen, "case {case}: {cols}x{rows} {text:?}");
        // And its text, all of it, the same.
        assert_eq!(s.all_text(), all, "case {case}: {cols}x{rows} {text:?}");
    }
}

#[test]
fn clearing_the_history_blanks_the_rows_above_the_cursor_too_when_asked() {
    let lines = b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\n> x";
    // Ten lines on four rows: six in the history.
    let mut s = Screen::new(10, 4);
    s.feed(lines);
    assert_eq!(s.history_len(), 6);
    s.clear_history(false);
    assert_eq!(s.history_len(), 0);
    assert_eq!(s.rows(), ["7", "8", "9", "> x"]);
    // With the rows above the cursor blank: the cursor, its row and the
    // rows below stay where they are, and a cursor saved.
    let mut s = Screen::new(10, 4);
    s.feed(lines);
    s.clear_history(true);
    assert_eq!(s.history_len(), 0);
    assert_eq!(s.rows(), ["", "", "", "> x"]);
    assert_eq!((s.cursor().row, s.cursor().col), (3, 3));
    let mut s = Screen::new(10, 4);
    s.feed(b"a\r\nb\r\nc\r\nd\x1b[1;2H\x1b7\x1b[3;1H");
    s.clear_history(true);
    assert_eq!(s.rows(), ["", "", "c", "d"]);
    s.feed(b"\x1b8");
    assert_eq!((s.cursor().row, s.cursor().col), (0, 1));
    // A line autowrap took on to the cursor's row is the cursor's row's
    // own once the row before is blank.
    let mut s = Screen::new(5, 3);
    s.feed(b"abcdefg");
    s.clear_history(true);
    assert_eq!(s.rows(), ["", "fg", ""]);
    assert_eq!(s.text_between((0, 0), (1, 4)), "\nfg");
    // The images shown go, as Ghostty's ⌘K takes them.
    let mut s = Screen::new(10, 4);
    s.set_cell_pixels(Some((10, 20)));
    s.feed(b"\x1b_Ga=T,f=24,s=1,v=1,q=2;AAAA\x1b\\\r\n\r\nx");
    assert_eq!(s.placements().len(), 1);
    s.clear_history(true);
    assert!(s.placements().is_empty());
    // The alternate screen's program keeps the screen as it drew it, and
    // the history stays.
    let mut s = Screen::new(10, 4);
    s.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\x1b[?1049h\x1b[3;1Hx");
    s.clear_history(true);
    assert_eq!(s.history_len(), 2);
    assert_eq!(s.rows(), ["", "", "x", ""]);
}

#[test]
fn all_the_text_is_the_history_and_the_main_screen_a_line_a_line() {
    // Lines that scrolled off, one autowrap made two rows of, a wide
    // character that went whole to the next row, blanks at line ends.
    let mut s = Screen::new(5, 3);
    s.feed("one  \r\n0123456789ab\r\nabcd日\r\nlast".as_bytes());
    assert!(s.history_len() > 0);
    assert_eq!(s.all_text(), "one\n0123456789ab\nabcd日\nlast");
    // Blank lines at the end are none of it; blank lines between are.
    let mut s = Screen::new(10, 5);
    s.feed(b"a\r\n\r\nb");
    assert_eq!(s.all_text(), "a\n\nb");
    // The main screen while the alternate one is shown.
    s.feed(b"\x1b[?1049hfull");
    assert_eq!(s.all_text(), "a\n\nb");
    assert_eq!(Screen::new(4, 2).all_text(), "");
}

#[test]
fn a_history_whose_bytes_go_round_their_buffer_loses_no_row_rewrapped() {
    // Kept to a few kilobytes, the history forgets its oldest rows as new
    // ones come, and its bytes go round the buffer that holds them: a row
    // there may be in two parts, its end at the buffer's start. Every
    // seventh line is wider than the screen, so that a new width lays the
    // history out anew; the rest are rows of their own at either width.
    // Laid out anew, it may cost a few bytes more, and forget its oldest
    // rows to keep within its bytes; no other line changes.
    let mut s = Screen::new(20, 3);
    s.set_history_bytes(3000);
    for i in 0..600 {
        let x = if i % 7 == 0 { 25 } else { i % 11 };
        s.feed(format!("line {i} {}\r\n", "x".repeat(x)).as_bytes());
        if i % 40 == 39 {
            let before = s.all_text();
            s.resize(if i % 80 == 39 { 30 } else { 20 }, 3);
            let after = s.all_text();
            assert!(before.ends_with(&after) && before.len() - after.len() < 64, "after line {i}: {after:?}\nis not the end of {before:?}");
        }
    }
}

#[test]
fn each_change_of_the_title_is_counted() {
    let mut s = Screen::new(20, 4);
    assert_eq!(s.title_version(), 0);
    s.feed(b"plain output\r\n");
    assert_eq!(s.title_version(), 0);
    s.feed(b"\x1b]0;first\x07");
    let v1 = s.title_version();
    assert!(v1 > 0);
    assert_eq!(s.title(), "first");
    s.feed(b"\x1b[22;2t\x1b]2;second\x1b\\");
    let v2 = s.title_version();
    assert!(v2 > v1);
    assert_eq!(s.title(), "second");
    s.feed(b"\x1b[23;2t");
    assert!(s.title_version() > v2);
    assert_eq!(s.title(), "first");
}

#[test]
fn lines_printed_many_at_a_time_on_a_tall_screen_and_around_every_edge_of_printable_match_one_at_a_time() {
    // A screen of more than 64 rows keeps the lines that stay on it on the
    // heap rather than the stack.
    let mut stream = Vec::new();
    for i in 0..200 {
        stream.extend_from_slice(format!("tall line {i:04}   \r\n").as_bytes());
    }
    for keep in [0usize, 50, 10_000] {
        let mut bulk = Screen::new(40, 80);
        let mut byte = Screen::new(40, 80);
        bulk.set_history_lines(keep);
        byte.set_history_lines(keep);
        bulk.feed(&stream);
        for &b in &stream {
            byte.feed(&[b]);
        }
        assert_eq!(bulk.snapshot(), byte.snapshot(), "tall screen keep={keep}");
        assert_eq!(bulk.history_total(), byte.history_total(), "tall screen total keep={keep}");
    }

    // The bytes either side of printable ASCII's edges, at every place in
    // the eight bytes read at once and the next eight.
    let mut mixed = b"a\r\nb\r\nc\r\n".to_vec();
    for pos in 0..16 {
        for &edge in &[0x00u8, 0x1f, 0x20, 0x7e, 0x7f, 0x80, 0xff] {
            mixed.extend(std::iter::repeat_n(b'x', pos));
            mixed.push(edge);
            mixed.extend_from_slice(b"tail\r\n");
        }
    }
    let mut bulk = Screen::new(30, 4);
    let mut byte = Screen::new(30, 4);
    bulk.feed(&mixed);
    for &b in &mixed {
        byte.feed(&[b]);
    }
    assert_eq!(bulk.snapshot(), byte.snapshot());
}

#[test]
fn narrowing_keeps_the_exact_suffix_that_fits_the_history_byte_limit() {
    let input = (0..19).map(|i| format!("{i:024}\r\n")).collect::<String>();
    let text = input.trim_end().replace("\r\n", "\n");
    // Each 24-column line becomes five rows. The blank cursor row
    // stays on screen, alone or with the last two rows of text. Make
    // room for everything, or for all but two lines and two more rows.
    let row = vt::HISTORY_ROW_BYTES;
    let line = 24 + 5 * row;
    for (rows, visible) in [(1, 0), (3, 9 + 2 * row)] {
        let all = 19 * line - visible;
        for (limit, expected) in [(all, &text[..]), (all - 2 * line - 2 * (5 + row), &text[2 * 25 + 10..])] {
            let mut s = Screen::new(24, rows);
            s.set_history_bytes(limit);
            s.feed(input.as_bytes());
            assert_eq!(s.all_text(), text);
            for cols in [5, 24] {
                s.resize(cols, rows);
                assert_eq!(s.all_text(), expected, "{limit} bytes at {cols} columns");
            }
        }
    }
}

#[test]
fn a_single_long_line_keeps_its_order_and_cursor_through_two_resizes() {
    let mut s = Screen::new(4, 3);
    let text = "abc日xyz👩🏽‍💻".repeat(2048);
    s.feed(b"top\r\n\x1b]8;;https://example.com\x1b\\");
    s.feed(text.as_bytes());
    s.feed(b"\x1b\\"); // Forget the last character for REP, as a resize does.
    let before = (s.snapshot(), s.history_total(), s.cursor());
    s.resize(80, 7);
    s.resize(4, 3);
    assert_eq!((s.history_total(), s.cursor()), (before.1, before.2));
    assert!(s.snapshot() == before.0);
}

#[test]
#[ignore = "a measurement: cargo test --release -p vt --test screen measure_resize -- --ignored --nocapture"]
fn measure_resize_of_one_line_wrapped_across_the_history() {
    for n in [12_000, 24_000, 48_000] {
        let mut s = screen(4, 3, &b"abcdefgh".repeat(n / 2));
        s.feed(b"\x1b\\");
        let before = s.snapshot();
        let start = std::time::Instant::now();
        s.resize(80, 3);
        let wider = start.elapsed();
        let start = std::time::Instant::now();
        s.resize(4, 3);
        println!("{n} rows, 4 to 80 columns {wider:?}, back to 4 {:?}", start.elapsed());
        assert!(s.snapshot() == before);
    }
}

/// How fast a screen takes output that scrolls into its history, as `cat`
/// of a large file writes it: lines of 80 columns on a screen as wide and
/// on one of 99 by 41, as a window of 1100 by 700 points is, in pieces of
/// 256 KiB, as the Core is given them.
#[test]
#[ignore = "a measurement: cargo test --release -p vt --test screen measure_output -- --ignored --nocapture"]
fn measure_output_scrolling_into_the_history() {
    let line = "The quick brown fox jumps over the lazy dog, 0123456789 ABCDEFGHIJKLMNOPQRSTUV\r\n";
    let output = line.repeat(1_250_000);
    for (cols, rows, keep) in [(99, 41, true), (99, 41, false), (80, 24, true), (99, 41, true), (99, 41, false), (80, 24, true)] {
        let mut s = Screen::new(cols, rows);
        if !keep {
            s.set_history_lines(0);
        }
        let started = std::time::Instant::now();
        for piece in output.as_bytes().chunks(256 << 10) {
            s.feed(piece);
        }
        let took = started.elapsed().as_secs_f64();
        println!("scrolling output, {cols}x{rows}, history {}: {:.0} MB/s ({:.0} ms for {} MB), {} rows kept", if keep { "kept" } else { "none" }, output.len() as f64 / 1e6 / took, took * 1e3, output.len() / 1_000_000, s.history_len());
    }
}
