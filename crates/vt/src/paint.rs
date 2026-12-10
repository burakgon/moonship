//! Drawing a screen onto another terminal, as `moonship attach` does: only
//! the rows that changed are written, and the modes that decide how that
//! terminal encodes keys, pastes and the mouse follow the program's.

use crate::unicode::joins;
use crate::{write_cell, write_pen, Cell, CursorShape, Modes, MouseFormat, MouseTracking, Screen, Style};

/// Remembers what the other terminal shows, so that each frame writes only
/// what changed.
#[derive(Debug, Default)]
pub struct Painter {
    last: Option<Frame>,
}

#[derive(Debug)]
struct Frame {
    size: (u16, u16),
    rows: Vec<Vec<Cell>>,
    modes: Modes,
    /// The screen's count of renumberings when the rows were taken: cells
    /// compare by what they show only while it stays the same.
    compactions: u64,
}

impl Painter {
    /// Bytes that bring a terminal showing the last frame, or a fresh one,
    /// to what `screen` shows now. A frame is drawn whole or not at all on
    /// terminals that know synchronized output.
    pub fn paint(&mut self, screen: &Screen) -> Vec<u8> {
        let (cols, rows) = screen.size();
        let modes = screen.modes();
        let mut out = b"\x1b[?2026h\x1b[?25l\x1b[0m".to_vec();
        let mut style = Style::DEFAULT;
        let last = self.last.take();
        // The other terminal keeps its modes whatever its rows show; before
        // the first frame they are unknown.
        let old_modes = last.as_ref().map(|frame| frame.modes);
        let old_rows = match last {
            Some(frame) if frame.size == (cols, rows) && frame.compactions == screen.compactions() => frame.rows,
            _ => {
                out.extend_from_slice(b"\x1b[H\x1b[2J");
                vec![vec![Cell::BLANK; usize::from(cols)]; usize::from(rows)]
            }
        };
        let mut new_rows = Vec::with_capacity(usize::from(rows));
        for (i, old) in old_rows.iter().enumerate() {
            let row = screen.line(i);
            if row != old.as_slice() {
                out.extend_from_slice(format!("\x1b[{};1H", i + 1).as_bytes());
                let end = row.iter().rposition(|cell| *cell != Cell::BLANK).map_or(0, |last| last + 1);
                let (mut before, mut place) = ("", false);
                for (col, cell) in row[..end].iter().enumerate() {
                    let text = screen.text(cell);
                    let Some(first) = text.chars().next() else { continue };
                    // A cell that would join the cluster before it, and one
                    // after a cluster the other terminal may give another
                    // width, is placed by its column.
                    if place || (!before.is_empty() && joins(before, first)) {
                        out.extend_from_slice(format!("\x1b[{}G", col + 1).as_bytes());
                    }
                    write_cell(&mut out, screen.links(), text, cell, &mut style);
                    place = cell.width() == 2 || text.chars().nth(1).is_some();
                    before = text;
                }
                if end < row.len() {
                    write_pen(&mut out, screen.links(), &mut style, Style::DEFAULT);
                    out.extend_from_slice(b"\x1b[K");
                }
            }
            new_rows.push(row.to_vec());
        }
        write_pen(&mut out, screen.links(), &mut style, Style::DEFAULT);
        write_mode_changes(&mut out, old_modes.as_ref(), &modes);
        match old_modes {
            // Pushed, so that letting go pops back to the other terminal's.
            None => out.extend_from_slice(format!("\x1b[>{}u", modes.keyboard).as_bytes()),
            Some(old) if old.keyboard != modes.keyboard => {
                out.extend_from_slice(format!("\x1b[={};1u", modes.keyboard).as_bytes());
            }
            Some(_) => {}
        }
        let cursor = screen.cursor();
        out.extend_from_slice(format!("\x1b[{};{}H", cursor.row + 1, cursor.col + 1).as_bytes());
        if modes.cursor_visible {
            out.extend_from_slice(b"\x1b[?25h");
        }
        out.extend_from_slice(b"\x1b[?2026l");
        self.last = Some(Frame { size: (cols, rows), rows: new_rows, modes, compactions: screen.compactions() });
        out
    }

    /// Makes the next frame draw every row, as when what the other
    /// terminal shows is unknown; its modes are still known.
    pub fn forget_rows(&mut self) {
        if let Some(frame) = &mut self.last {
            frame.size = (0, 0);
        }
    }

    /// Bytes that put back every mode painting changed on the other
    /// terminal, for when it is handed back to its own user.
    pub fn release(&mut self) -> Vec<u8> {
        let mut out = b"\x1b[0m".to_vec();
        if let Some(frame) = self.last.take() {
            write_mode_changes(&mut out, Some(&frame.modes), &NEW);
            out.extend_from_slice(b"\x1b[<u");
        }
        out.extend_from_slice(b"\x1b[?25h");
        out
    }
}

/// The modes of a terminal no program has touched.
const NEW: Modes = Modes {
    origin: false,
    autowrap: true,
    insert: false,
    newline: false,
    cursor_visible: true,
    cursor_shape: None,
    cursor_blink: None,
    app_cursor_keys: false,
    app_keypad: false,
    bracketed_paste: false,
    focus_events: false,
    mouse: MouseTracking::None,
    mouse_format: MouseFormat::Default,
    alternate_scroll: true,
    synchronized: false,
    reverse_video: false,
    keyboard: 0,
    modify_other_keys: 0,
    alt_screen: false,
};

/// Writes what changes the other terminal's modes from `old`, or from
/// whatever they are when unknown, to `new`: the modes that decide how it
/// takes input and how its cursor looks, but for the keyboard flags.
fn write_mode_changes(out: &mut Vec<u8>, old: Option<&Modes>, new: &Modes) {
    let unknown = old.is_none();
    let old = old.unwrap_or(new);
    let flags = [
        (old.app_cursor_keys, new.app_cursor_keys, "?1"),
        (old.bracketed_paste, new.bracketed_paste, "?2004"),
        (old.focus_events, new.focus_events, "?1004"),
        (old.alternate_scroll, new.alternate_scroll, "?1007"),
        (old.reverse_video, new.reverse_video, "?5"),
    ];
    for (was, is, mode) in flags {
        if unknown || was != is {
            out.extend_from_slice(format!("\x1b[{mode}{}", if is { 'h' } else { 'l' }).as_bytes());
        }
    }
    if unknown || old.app_keypad != new.app_keypad {
        out.extend_from_slice(if new.app_keypad { b"\x1b=" } else { b"\x1b>" });
    }
    if unknown || old.modify_other_keys != new.modify_other_keys {
        out.extend_from_slice(format!("\x1b[>4;{}m", new.modify_other_keys).as_bytes());
    }
    if unknown {
        out.extend_from_slice(b"\x1b[?9l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1015l\x1b[?1016l");
    }
    if unknown || old.mouse != new.mouse {
        let mode = |m: MouseTracking| match m {
            MouseTracking::None => None,
            MouseTracking::Press => Some(9),
            MouseTracking::PressRelease => Some(1000),
            MouseTracking::Drag => Some(1002),
            MouseTracking::Motion => Some(1003),
        };
        if let Some(m) = mode(old.mouse).filter(|_| !unknown) {
            out.extend_from_slice(format!("\x1b[?{m}l").as_bytes());
        }
        if let Some(m) = mode(new.mouse) {
            out.extend_from_slice(format!("\x1b[?{m}h").as_bytes());
        }
    }
    if unknown || old.mouse_format != new.mouse_format {
        let mode = |f: MouseFormat| match f {
            MouseFormat::Default => None,
            MouseFormat::Utf8 => Some(1005),
            MouseFormat::Sgr => Some(1006),
            MouseFormat::Urxvt => Some(1015),
            MouseFormat::SgrPixels => Some(1016),
        };
        if let Some(m) = mode(old.mouse_format).filter(|_| !unknown) {
            out.extend_from_slice(format!("\x1b[?{m}l").as_bytes());
        }
        if let Some(m) = mode(new.mouse_format) {
            out.extend_from_slice(format!("\x1b[?{m}h").as_bytes());
        }
    }
    if unknown || (old.cursor_shape, old.cursor_blink) != (new.cursor_shape, new.cursor_blink) {
        match (new.cursor_shape, new.cursor_blink) {
            (Some(shape), blink) => {
                let base = match shape {
                    CursorShape::Block => 1,
                    CursorShape::Underline => 3,
                    CursorShape::Bar => 5,
                };
                out.extend_from_slice(format!("\x1b[{} q", base + u8::from(blink == Some(false))).as_bytes());
            }
            (None, blink) => {
                out.extend_from_slice(b"\x1b[0 q");
                if let Some(blink) = blink {
                    out.extend_from_slice(if blink { b"\x1b[?12h" } else { b"\x1b[?12l" });
                }
            }
        }
    }
}
