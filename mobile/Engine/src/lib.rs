//! iOS borrows a whole display list in one call, including the original
//! graphemes, their column positions, and the engine's Kitty placements.
//! Only this module crosses the C boundary. vt stays safe Rust.
mod links;
use std::{slice, str};
use vt::{
    Attrs, ColorKind, CursorShape, Key, KeyAction, KeyEvent, Modifiers, Mouse, MouseButton,
    MouseEvent, MouseTracking, Screen, Wheel,
};

// Keep the generated Unicode table and the rasterizer owned by the desktop
// module. rustfmt must not rewrite those sources through this crate.
#[rustfmt::skip]
#[path = "../../../crates/moonship/src/app/boxes.rs"]
mod boxes;
#[rustfmt::skip]
#[path = "../../../crates/moonship/src/app/sprites.rs"]
mod sprites;

/// Rasterize independently of a viewer so a borrowed frame remains valid.
/// Swift caches the mask, tinted by the foreground at draw time.
#[unsafe(no_mangle)]
extern "C" fn ms_sprite(
    code: u32,
    width: u16,
    height: u16,
    thickness: u16,
    output: *mut u8,
    capacity: usize,
) -> u8 {
    let (width, height) = (usize::from(width), usize::from(height));
    if output.is_null()
        || !(0x2500..=0x259f).contains(&code)
        || !(1..=256).contains(&width)
        || !(1..=512).contains(&height)
        || capacity != width * height
    {
        return 0;
    }
    let light = usize::from(thickness).min(width.min(height).div_ceil(3));
    let Some(coverage) =
        char::from_u32(code).and_then(|c| sprites::sprite(c, width, height, light))
    else {
        return 0;
    };
    // SAFETY: the caller owns a writable output buffer of capacity bytes,
    // checked above. The sprite is a new allocation of width * height bytes.
    unsafe { output.copy_from_nonoverlapping(coverage.as_ptr(), capacity) };
    1
}

#[derive(Debug)]
struct Viewer {
    screen: Screen,
    runs: Vec<Run>,
    text: Vec<u8>,
    images: Vec<Picture>,
    replies: Vec<u8>,
    clipboard: Vec<u8>,
    scratch: Vec<u8>,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
struct Bytes {
    data: *const u8,
    count: usize,
}

impl Bytes {
    fn of(bytes: &[u8]) -> Self {
        Self {
            data: bytes.as_ptr(),
            count: bytes.len(),
        }
    }

    fn read(&self) -> &[u8] {
        if self.data.is_null() || self.count == 0 {
            return &[];
        }
        // SAFETY: The Swift caller holds the buffer for the duration of the call.
        unsafe { slice::from_raw_parts(self.data, self.count) }
    }

    fn text(&self) -> &str {
        str::from_utf8(self.read()).unwrap_or("")
    }
}

#[repr(C)]
#[derive(Debug)]
struct Run {
    offset: u32,
    length: u32,
    fg: u32,
    bg: u32,
    underline_color: u32,
    row: u16,
    col: u16,
    columns: u16,
    attrs: u8,
    underline: u8,
}

#[repr(C)]
#[derive(Debug)]
struct Picture {
    bytes: Bytes,
    serial: u64,
    width: u32,
    height: u32,
    format: u32,
    row: i32,
    col: i32,
    z: i32,
    columns: u32,
    rows: u32,
    source: [u32; 4],
    offset: [u32; 2],
    fit: [u32; 2],
    /// The columns and rows of the box the whole image is fit in, its
    /// proportions kept, where a program's placeholders show a part of it
    /// on these cells, and which column and row of that box the first of
    /// them is; 0 for an image put in a place of its own.
    held: [u32; 2],
    at: [u32; 2],
}

#[repr(C)]
#[derive(Debug)]
struct Frame {
    text: Bytes,
    runs: *const Run,
    run_count: usize,
    images: *const Picture,
    image_count: usize,
    first: u64,
    columns: u16,
    rows: u16,
    column: u16,
    row: u16,
    cursor: u8,
    reverse: u8,
    mouse: u8,
    alternate: u8,
    synchronized: u8,
    bracketed_paste: u8,
}

#[unsafe(no_mangle)]
extern "C" fn ms_new(columns: u16, rows: u16) -> *mut Viewer {
    let mut screen = Screen::new(columns, rows);
    // The Core owns scrollback. An Attach is only a view of the live grid.
    screen.set_history_lines(0);
    screen.track_prompts();
    Box::into_raw(Box::new(Viewer {
        screen,
        runs: vec![],
        text: vec![],
        images: vec![],
        replies: vec![],
        clipboard: vec![],
        scratch: vec![],
    }))
}

#[unsafe(no_mangle)]
extern "C" fn ms_free(ptr: *mut Viewer) {
    if !ptr.is_null() {
        // SAFETY: Swift's sole owner releases the Box exactly once in deinit.
        drop(unsafe { Box::from_raw(ptr) });
    }
}

#[unsafe(no_mangle)]
extern "C" fn ms_feed(v: &mut Viewer, input: Bytes) {
    v.screen.feed(input.read());
    v.replies.clear();
    v.clipboard.clear();
    for event in v.screen.take_events() {
        match event {
            vt::Event::Reply(bytes) => v.replies.extend(bytes),
            vt::Event::Clipboard(text) => v.clipboard = text.into_bytes(),
            _ => {}
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn ms_replies(v: &Viewer) -> Bytes {
    Bytes::of(&v.replies)
}

#[unsafe(no_mangle)]
extern "C" fn ms_clipboard(v: &Viewer) -> Bytes {
    Bytes::of(&v.clipboard)
}

#[unsafe(no_mangle)]
extern "C" fn ms_number(v: &mut Viewer, first: u64) {
    // Row IDs originate at the remote Core. Leave room for a growing
    // history and for signed offsets used by the viewer.
    let capacity = (i64::MAX as u64 / 2).saturating_sub(v.screen.history_total());
    v.screen.number_history_from(first.min(capacity));
}

#[unsafe(no_mangle)]
extern "C" fn ms_sync(v: &Viewer) -> u8 {
    v.screen.modes().synchronized.into()
}
#[unsafe(no_mangle)]
extern "C" fn ms_alt(v: &Viewer) -> u8 {
    v.screen.modes().alt_screen.into()
}
#[unsafe(no_mangle)]
extern "C" fn ms_tracks_mouse(v: &Viewer) -> u8 {
    (v.screen.modes().mouse != MouseTracking::None).into()
}
#[unsafe(no_mangle)]
extern "C" fn ms_first(v: &Viewer) -> u64 {
    v.screen.history_total()
}
#[unsafe(no_mangle)]
extern "C" fn ms_start(v: &Viewer) -> u64 {
    v.screen.history_start()
}
#[unsafe(no_mangle)]
extern "C" fn ms_prompt(v: &Viewer, from: u64, forward: u8) -> u64 {
    v.screen.prompt_row(from, forward != 0).unwrap_or(u64::MAX)
}

#[unsafe(no_mangle)]
extern "C" fn ms_restore_prompts(v: &mut Viewer, previous: &Viewer) {
    v.screen.restore_prompt_rows(&previous.screen);
}

#[unsafe(no_mangle)]
extern "C" fn ms_clear_prompts(v: &mut Viewer) {
    v.screen.clear_prompt_rows();
}

#[unsafe(no_mangle)]
extern "C" fn ms_keep_history(v: &mut Viewer) {
    v.screen.set_history_lines(vt::HISTORY_LINES)
}
/// A small read-through buffer for a connected mobile viewer. Preserve
/// the Core's absolute row numbers and limit memory even for long lines.
#[unsafe(no_mangle)]
extern "C" fn ms_recent_history(v: &mut Viewer) {
    v.screen.set_history_bytes(2 << 20);
    v.screen.set_history_lines(2048);
}
#[unsafe(no_mangle)]
extern "C" fn ms_viewport(v: &mut Viewer, top: u64) -> Bytes {
    v.scratch = v
        .screen
        .viewport(top.clamp(v.screen.history_start(), v.screen.history_total()));
    Bytes::of(&v.scratch)
}

#[unsafe(no_mangle)]
extern "C" fn ms_clear_history(v: &mut Viewer) {
    v.screen.clear_history(true);
}

#[repr(C)]
#[derive(Default)]
struct Match {
    first_row: u64,
    last_row: u64,
    first_column: u32,
    last_column: u32,
    index: u32,
    total: u32,
    done: u8,
    found: u8,
}

#[unsafe(no_mangle)]
extern "C" fn ms_find_start(
    v: &Viewer,
    query: Bytes,
    row: u64,
    col: u32,
    backwards: u8,
    copying: u8,
) -> *mut vt::Finder {
    let from = (row, col as usize);
    let search = if copying != 0 {
        v.screen.start_copy_find(query.text(), from, backwards != 0)
    } else {
        v.screen
            .start_find(query.text(), from, backwards != 0, true)
    };
    Box::into_raw(Box::new(search))
}

#[unsafe(no_mangle)]
extern "C" fn ms_find_step(v: &Viewer, finder: &mut vt::Finder) -> Match {
    // Yield between slices so a long history cannot monopolize UI input.
    let Some(count) = finder.step(&v.screen, std::time::Duration::from_millis(2)) else {
        return Match::default();
    };
    let Some(place) = count.found else {
        return Match {
            done: 1,
            ..Match::default()
        };
    };
    Match {
        first_row: place.first.0,
        last_row: place.last.0,
        first_column: place.first.1 as u32,
        last_column: place.last.1 as u32,
        index: count.index,
        total: count.total,
        done: 1,
        found: 1,
    }
}

#[unsafe(no_mangle)]
extern "C" fn ms_find_free(ptr: *mut vt::Finder) {
    if !ptr.is_null() {
        // SAFETY: Swift releases its one finder in defer, including cancellation.
        drop(unsafe { Box::from_raw(ptr) });
    }
}

#[repr(C)]
struct Moved {
    row: u64,
    start: u64,
    col: u32,
}

// Keep this table in step with the tags in crates/moonship/src/wire.rs.
const MOTIONS: &[vt::Motion] = {
    use vt::Motion::*;
    &[
        Stay,
        Left,
        Right,
        Up,
        Down,
        WordForward,
        WordBackward,
        WordEnd,
        BigWordForward,
        BigWordBackward,
        BigWordEnd,
        LineStart,
        FirstNonBlank,
        LineEnd,
        HistoryTop,
        HistoryBottom,
        ParagraphBackward,
        ParagraphForward,
        Char {
            forward: true,
            till: false,
        },
        Char {
            forward: false,
            till: false,
        },
        Char {
            forward: true,
            till: true,
        },
        Char {
            forward: false,
            till: true,
        },
    ]
};

#[unsafe(no_mangle)]
extern "C" fn ms_motion(
    v: &Viewer,
    row: u64,
    col: u32,
    tag: u32,
    times: u32,
    text: Bytes,
) -> Moved {
    let motion = MOTIONS
        .get(tag as usize)
        .copied()
        .unwrap_or(vt::Motion::Stay);
    let (row, col) = v.screen.copy_motion(
        (row, col as usize),
        motion,
        times.clamp(1, 9999),
        text.text(),
    );
    Moved {
        row,
        start: v.screen.copy_rows().0,
        col: col as u32,
    }
}

#[unsafe(no_mangle)]
extern "C" fn ms_copy_text(
    v: &mut Viewer,
    row: u64,
    col: u32,
    end_row: u64,
    end_col: u32,
    shape: u32,
) -> Bytes {
    let shape = match shape {
        1 => vt::Shape::Rows,
        2 => vt::Shape::Block,
        _ => vt::Shape::Cells,
    };
    v.scratch = v
        .screen
        .copy_text((row, col as usize), (end_row, end_col as usize), shape)
        .into_bytes();
    Bytes::of(&v.scratch)
}

#[unsafe(no_mangle)]
extern "C" fn ms_resize(v: &mut Viewer, columns: u16, rows: u16) {
    v.screen.resize(columns, rows);
}

fn color(c: vt::Color) -> u32 {
    match c.kind() {
        ColorKind::Default => 0,
        ColorKind::Indexed(i) => 0x01000000 | i as u32,
        ColorKind::Rgb(r, g, b) => u32::from_be_bytes([2, r, g, b]),
    }
}

fn attrs(a: Attrs) -> u8 {
    [
        Attrs::BOLD,
        Attrs::DIM,
        Attrs::ITALIC,
        Attrs::BLINK,
        Attrs::INVERSE,
        Attrs::HIDDEN,
        Attrs::STRIKE,
        Attrs::OVERLINE,
    ]
    .iter()
    .enumerate()
    .fold(0, |mask, (bit, attr)| {
        mask | ((a.contains(*attr) as u8) << bit)
    })
}

#[unsafe(no_mangle)]
extern "C" fn ms_frame(v: &mut Viewer) -> Frame {
    let s = &v.screen;
    let (columns, rows) = s.size();
    let cursor = s.cursor();
    let modes = s.modes();
    v.runs.clear();
    v.text.clear();
    v.images.clear();
    // Where an image is shown on a program's text, nothing is to be read.
    let said = |cell| match s.text(cell) {
        text if vt::is_placeholder(text) => " ",
        text => text,
    };
    for row in 0..rows {
        let cells = s.line(row.into());
        let mut i = 0;
        while i < cells.len() {
            let cell = &cells[i];
            let style = cell.style;
            if cell.width() == 0 || (*cell == vt::Cell::BLANK && !modes.reverse_video) {
                i += 1;
                continue;
            }
            let start = i;
            let offset = v.text.len();
            let text = said(cell);
            v.text.extend(text.as_bytes());
            i += cell.width();
            // ASCII with the same pen can be drawn in a single CoreText call.
            // Place non-ASCII clusters at their own column even with fallback fonts.
            if text.is_ascii() && cell.width() == 1 {
                while let Some(next) = cells.get(i) {
                    let t = said(next);
                    if next.style != style || next.width() != 1 || !t.is_ascii() {
                        break;
                    }
                    v.text.extend(t.as_bytes());
                    i += 1;
                }
            }
            v.runs.push(Run {
                offset: offset as u32,
                length: (v.text.len() - offset) as u32,
                fg: color(style.fg),
                bg: color(style.bg),
                underline_color: color(style.underline_color),
                row,
                col: start as u16,
                columns: (i - start) as u16,
                attrs: attrs(style.attrs),
                underline: style.underline as u8,
            });
        }
    }
    let picture = |img: &vt::Image| Picture {
        bytes: Bytes::of(&img.data),
        serial: img.serial,
        width: img.width,
        height: img.height,
        format: match img.format {
            vt::ImageFormat::Rgb => 0,
            vt::ImageFormat::Rgba => 1,
            vt::ImageFormat::Png => 2,
        },
        row: 0,
        col: 0,
        z: -1,
        columns: 0,
        rows: 0,
        source: [0, 0, img.width, img.height],
        offset: [0; 2],
        fit: [0; 2],
        held: [0; 2],
        at: [0; 2],
    };
    for p in s.placements() {
        v.images.push(Picture {
            row: p.row as i32,
            col: p.col as i32,
            z: p.z,
            columns: p.cols,
            rows: p.rows,
            source: p.source,
            offset: [p.offset.0, p.offset.1],
            fit: [p.fit.0, p.fit.1],
            ..picture(p.image)
        });
    }
    for p in s.held(s) {
        let (columns, rows) = (p.cols as u32, p.rows as u32);
        v.images.push(Picture {
            row: p.row as i32,
            col: p.col as i32,
            columns,
            rows,
            fit: [columns, rows],
            held: [p.fit.0, p.fit.1],
            at: [p.at.0, p.at.1],
            ..picture(p.image)
        });
    }
    Frame {
        text: Bytes::of(&v.text),
        runs: v.runs.as_ptr(),
        run_count: v.runs.len(),
        images: v.images.as_ptr(),
        image_count: v.images.len(),
        first: s.history_total(),
        columns,
        rows,
        column: cursor.col as u16,
        row: cursor.row as u16,
        cursor: if !modes.cursor_visible {
            0
        } else {
            match modes.cursor_shape {
                None => 1,
                Some(CursorShape::Block) => 2,
                Some(CursorShape::Underline) => 3,
                Some(CursorShape::Bar) => 4,
            }
        },
        reverse: modes.reverse_video.into(),
        mouse: (modes.mouse != MouseTracking::None).into(),
        alternate: modes.alt_screen.into(),
        synchronized: modes.synchronized.into(),
        bracketed_paste: modes.bracketed_paste.into(),
    }
}

#[unsafe(no_mangle)]
extern "C" fn ms_key(v: &mut Viewer, code: u16, mods: u8, action: u8, input: Bytes) -> Bytes {
    let text = input.text();
    let key = match code {
        0 => match text.chars().next() {
            Some(c) => Key::Char(c.to_ascii_lowercase()),
            None => return Bytes::of(&[]),
        },
        1 => Key::Escape,
        2 => Key::Enter,
        3 => Key::Tab,
        4 => Key::Backspace,
        5 => Key::Insert,
        6 => Key::Delete,
        7 => Key::Left,
        8 => Key::Right,
        9 => Key::Up,
        10 => Key::Down,
        11 => Key::PageUp,
        12 => Key::PageDown,
        13 => Key::Home,
        14 => Key::End,
        21..=55 => Key::F((code - 20) as u8),
        _ => return Bytes::of(&[]),
    };
    let modifiers = Modifiers(mods);
    v.scratch = v.screen.modes().key(&KeyEvent {
        key,
        action: match action {
            1 => KeyAction::Repeat,
            2 => KeyAction::Release,
            _ => KeyAction::Press,
        },
        modifiers,
        shifted: if modifiers.contains(Modifiers::SHIFT) {
            text.chars().next()
        } else {
            None
        },
        base: None,
        text: if mods & 12 == 0 && action != 2 {
            text
        } else {
            ""
        },
    });
    Bytes::of(&v.scratch)
}

#[unsafe(no_mangle)]
extern "C" fn ms_mouse(
    v: &mut Viewer,
    event: u8,
    col: u16,
    row: u16,
    x: u32,
    y: u32,
    mods: u8,
) -> Bytes {
    let event = match event {
        0 => MouseEvent::Press(MouseButton::Left),
        1 => MouseEvent::Release(MouseButton::Left),
        2 => MouseEvent::Motion {
            held: Some(MouseButton::Left),
        },
        3 => MouseEvent::Wheel(Wheel::Up),
        4 => MouseEvent::Wheel(Wheel::Down),
        _ => return Bytes::of(&[]),
    };
    v.scratch = v
        .screen
        .modes()
        .mouse(Mouse {
            event,
            col,
            row,
            x,
            y,
            modifiers: Modifiers(mods),
        })
        .unwrap_or_default();
    Bytes::of(&v.scratch)
}

#[unsafe(no_mangle)]
extern "C" fn ms_link(
    v: &mut Viewer,
    row: u16,
    col: u16,
    older: Option<&Viewer>,
    newer: Option<&Viewer>,
) -> Bytes {
    v.scratch = links::with_context(
        &v.screen,
        row.into(),
        col.into(),
        older.map(|v| &v.screen),
        newer.map(|v| &v.screen),
    )
    .unwrap_or_default()
    .into_bytes();
    Bytes::of(&v.scratch)
}

#[unsafe(no_mangle)]
extern "C" fn ms_paste(v: &mut Viewer, text: Bytes) -> Bytes {
    v.scratch = v.screen.modes().paste(text.text());
    Bytes::of(&v.scratch)
}

#[unsafe(no_mangle)]
extern "C" fn ms_transcript(v: &mut Viewer) -> Bytes {
    v.scratch = v.screen.all_text().into_bytes();
    Bytes::of(&v.scratch)
}

#[unsafe(no_mangle)]
extern "C" fn ms_screen_text(v: &mut Viewer) -> Bytes {
    v.scratch = v.screen.rows().join("\n").into_bytes();
    Bytes::of(&v.scratch)
}

#[unsafe(no_mangle)]
extern "C" fn ms_copy(v: &mut Viewer, row: u16, col: u16, end_row: u16, end_col: u16) -> Bytes {
    let (cols, rows) = v.screen.size();
    let point = |r: u16, c: u16| ((r.min(rows - 1)) as usize, (c.min(cols - 1)) as usize);
    let (a, b) = (point(row, col), point(end_row, end_col));
    v.scratch = v.screen.text_between(a.min(b), a.max(b)).into_bytes();
    Bytes::of(&v.scratch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sprite_masks_match_the_desktop_and_reject_bad_buffers() {
        let mut data = [0u8; 11 * 23];
        for code in 0x2500..=0x259f {
            assert_eq!(ms_sprite(code, 11, 23, 2, data.as_mut_ptr(), data.len()), 1);
            let expected = sprites::sprite(char::from_u32(code).unwrap(), 11, 23, 2).unwrap();
            assert_eq!(data.as_slice(), expected);
            assert!(data.iter().any(|&byte| byte > 0));
        }
        data.fill(9);
        for (code, w, h, n) in [
            (0x2588, 11, 23, 0),
            (0x2588, 0, 23, 0),
            (0x2588, 257, 23, 5911),
            (0x24ff, 11, 23, data.len()),
            (0x25a0, 11, 23, data.len()),
        ] {
            assert_eq!(ms_sprite(code, w, h, 1, data.as_mut_ptr(), n), 0);
        }
        assert_eq!(data, [9; 11 * 23]);
    }

    #[test]
    fn frame_preserves_wide_clusters_color_and_input_modes() {
        let p = ms_new(30, 5);
        // SAFETY: the only reference, used before ms_free.
        let v = unsafe { &mut *p };
        ms_feed(
            v,
            Bytes::of("\x1b[1;38;2;1;2;3mHi好👩‍🔧!\x1b[?2004h".as_bytes()),
        );
        let f = ms_frame(v);
        assert_eq!(f.column, 7);
        assert_eq!(v.runs[0].fg, 0x02010203);
        assert_eq!(v.runs[1].columns, 2);
        assert_eq!(v.runs[2].col, 4);
        assert_eq!(v.runs[3].col, 6);
        assert_eq!(
            ms_paste(v, Bytes::of(b"go\x1b")).read(),
            b"\x1b[200~go\x1b[201~"
        );
        assert_eq!(ms_key(v, 0, 4, 0, Bytes::of(b"c")).read(), [3]);
        assert_eq!(ms_key(v, 9, 0, 0, Bytes::of(b"")).read(), b"\x1b[A");
        ms_feed(v, Bytes::of(b"\x1b[?1h\x1b[?25l"));
        assert_eq!(ms_frame(v).cursor, 0);
        assert_eq!(ms_key(v, 9, 0, 0, Bytes::of(b"")).read(), b"\x1bOA");
        ms_free(p);
    }

    #[test]
    fn local_search_counts_wrapped_unicode_and_moves_across_wide_cells() {
        let ptr = ms_new(12, 3);
        // SAFETY: unique reference to the viewer until ms_free below.
        let v = unsafe { &mut *ptr };
        ms_keep_history(v);
        ms_feed(
            v,
            Bytes::of("0123456789İstanbul\r\n東京\r\nİstanbul\r\nlast".as_bytes()),
        );
        let search = ms_find_start(v, Bytes::of(b"istanbul"), u64::MAX, 0, 1, 0);
        // SAFETY: unique reference to this search until ms_find_free.
        let finder = unsafe { &mut *search };
        let result = loop {
            let hit = ms_find_step(v, finder);
            if hit.done != 0 {
                break hit;
            }
        };
        assert_eq!((result.found, result.total, result.index), (1, 2, 1));
        assert_eq!(
            ms_copy_text(
                v,
                result.first_row,
                result.first_column,
                result.last_row,
                result.last_column,
                0
            )
            .text(),
            "İstanbul"
        );
        ms_find_free(search);
        let position = ms_motion(v, 2, 0, 2, 1, Bytes::of(b""));
        assert_eq!((position.row, position.col), (2, 2));
        assert_eq!(ms_copy_text(v, 2, 0, 2, 3, 0).text(), "東京");
        assert_eq!(ms_motion(v, 2, 0, 14, 1, Bytes::of(b"")).row, 0);
        ms_clear_history(v);
        assert_eq!(ms_start(v), ms_first(v));
        ms_free(ptr);
    }

    #[test]
    fn remote_history_offset_cannot_overflow_the_viewport() {
        let p = ms_new(10, 2);
        // SAFETY: the only reference, used before ms_free.
        let v = unsafe { &mut *p };
        ms_number(v, u64::MAX);
        ms_number(v, u64::MAX);
        ms_feed(v, Bytes::of(b"a\r\nb\r\nc\r\n"));
        assert!(ms_first(v) < i64::MAX as u64);
        assert!(ms_viewport(v, u64::MAX).count > 0);
        ms_free(p);
    }

    #[test]
    fn recent_output_is_local_bounded_and_uses_remote_row_numbers() {
        let p = ms_new(18, 4);
        // SAFETY: only reference, used before ms_free.
        let v = unsafe { &mut *p };
        ms_number(v, 1_500_000);
        ms_recent_history(v);
        ms_feed(v, Bytes::of(&b"numbered\r\n".repeat(3000)));
        assert_eq!(ms_first(v), 1_502_997);
        assert_eq!(ms_start(v), ms_first(v) - 2048);
        let older = ms_viewport(v, ms_first(v) - 1);
        assert!(older.read().windows(8).any(|word| word == b"numbered"));
        ms_free(p);
    }

    #[test]
    fn viewer_does_not_collect_unbounded_history() {
        let p = ms_new(15, 4);
        // SAFETY: the only reference, used before ms_free.
        let v = unsafe { &mut *p };
        ms_number(v, 110);
        ms_feed(v, Bytes::of(&b"hello\r\n".repeat(1000)));
        assert_eq!(ms_frame(v).first, 1107);
        assert_eq!(v.screen.history_len(), 0);
        assert_eq!(ms_link(v, 65535, 1, None, None).count, 0);
        ms_free(p);
    }
}
