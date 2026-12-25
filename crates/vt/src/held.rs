//! Images shown on cells of text, the kitty graphics protocol's Unicode
//! placeholders: a program sends an image, says how many columns and rows it
//! is fit in (`U=1`), and prints U+10EEEE where its cells are to be. The
//! color of each names the image, the color of its underline the place, and
//! the marks on it which row and column of the box it is. So the image goes
//! wherever the program's text goes: it scrolls with it, is cut with it, and
//! is gone once something else is written there.
//!
//! The rules are kitty's, in the research note on the protocol.

use crate::{Cell, Color, ColorKind, graphics::Image};

/// The character a program prints in each cell an image is shown on.
pub const PLACEHOLDER: char = '\u{10eeee}';

/// Whether `text`, a cell's, is a placeholder: nothing to read or to draw
/// as a letter.
#[inline]
pub fn is_placeholder(text: &str) -> bool {
    text.as_bytes().first() == Some(&0xf4) && text.starts_with(PLACEHOLDER)
}

/// `text`, a row's, as a reader has it: a blank for each placeholder.
pub(crate) fn said(text: String) -> String {
    if !text.contains(PLACEHOLDER) {
        return text;
    }
    let blanked: String = crate::graphemes(&text).map(|cluster| if is_placeholder(cluster) { " " } else { cluster }).collect();
    blanked.trim_end().to_owned()
}

/// The marks that number a row, a column, and the last byte of an image's
/// id: the first of them is 0, the next 1, and so on, as kitty's table
/// (`rowcolumn-diacritics.txt`) has them, 297 in all.
const MARKS: [(u32, u32); 86] = [
    (0x305, 0x305), (0x30d, 0x30e), (0x310, 0x310), (0x312, 0x312), (0x33d, 0x33f), (0x346, 0x346), (0x34a, 0x34c), (0x350, 0x352), (0x357, 0x357),
    (0x35b, 0x35b), (0x363, 0x36f), (0x483, 0x487), (0x592, 0x595), (0x597, 0x599), (0x59c, 0x5a1), (0x5a8, 0x5a9), (0x5ab, 0x5ac), (0x5af, 0x5af),
    (0x5c4, 0x5c4), (0x610, 0x617), (0x657, 0x65b), (0x65d, 0x65e), (0x6d6, 0x6dc), (0x6df, 0x6e2), (0x6e4, 0x6e4), (0x6e7, 0x6e8), (0x6eb, 0x6ec),
    (0x730, 0x730), (0x732, 0x733), (0x735, 0x736), (0x73a, 0x73a), (0x73d, 0x73d), (0x73f, 0x741), (0x743, 0x743), (0x745, 0x745), (0x747, 0x747),
    (0x749, 0x74a), (0x7eb, 0x7f1), (0x7f3, 0x7f3), (0x816, 0x819), (0x81b, 0x823), (0x825, 0x827), (0x829, 0x82d), (0x951, 0x951), (0x953, 0x954),
    (0xf82, 0xf83), (0xf86, 0xf87), (0x135d, 0x135f), (0x17dd, 0x17dd), (0x193a, 0x193a), (0x1a17, 0x1a17), (0x1a75, 0x1a7c), (0x1b6b, 0x1b6b),
    (0x1b6d, 0x1b73), (0x1cd0, 0x1cd2), (0x1cda, 0x1cdb), (0x1ce0, 0x1ce0), (0x1dc0, 0x1dc1), (0x1dc3, 0x1dc9), (0x1dcb, 0x1dcc), (0x1dd1, 0x1de6),
    (0x1dfe, 0x1dfe), (0x20d0, 0x20d1), (0x20d4, 0x20d7), (0x20db, 0x20dc), (0x20e1, 0x20e1), (0x20e7, 0x20e7), (0x20e9, 0x20e9), (0x20f0, 0x20f0),
    (0x2cef, 0x2cf1), (0x2de0, 0x2dff), (0xa66f, 0xa66f), (0xa67c, 0xa67d), (0xa6f0, 0xa6f1), (0xa8e0, 0xa8f1), (0xaab0, 0xaab0), (0xaab2, 0xaab3),
    (0xaab7, 0xaab8), (0xaabe, 0xaabf), (0xaac1, 0xaac1), (0xfe20, 0xfe26), (0x10a0f, 0x10a0f), (0x10a38, 0x10a38), (0x1d185, 0x1d189),
    (0x1d1aa, 0x1d1ad), (0x1d242, 0x1d244),
];

/// The number a mark stands for.
fn mark(c: char) -> Option<u32> {
    let c = u32::from(c);
    let mut before = 0;
    for (first, last) in MARKS {
        if c < first {
            return None;
        }
        if c <= last {
            return Some(before + c - first);
        }
        before += last - first + 1;
    }
    None
}

/// The number a color stands for: its place among the 256, or its red,
/// green and blue; 0 for the default one.
fn number(color: Color) -> u32 {
    match color.kind() {
        ColorKind::Default => 0,
        ColorKind::Indexed(n) => n.into(),
        ColorKind::Rgb(r, g, b) => u32::from_be_bytes([0, r, g, b]),
    }
}

/// What a placeholder says: the image and the place by their ids, and the
/// row and column of the box it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    /// The image's id without its last byte, which `high` is.
    low: u32,
    high: u32,
    place: u32,
    row: u32,
    col: u32,
}

impl Spot {
    /// What the placeholder `text` in `cell` says, after the placeholder
    /// left of it, if one is there: what its marks leave out goes on from
    /// that one, of the same colors, as kitty's rules have it.
    fn read(cell: &Cell, text: &str, left: Option<Spot>) -> Spot {
        let mut marks = text.chars().skip(1).map(mark);
        let mut next = || marks.next().flatten();
        let (row, col, high) = (next(), next(), next());
        let (low, place) = (number(cell.style.fg), number(cell.style.underline_color));
        let left = left.filter(|left| (left.low, left.place) == (low, place));
        match (row, col, high, left) {
            (None, None, None, Some(left)) => Spot { col: left.col + 1, ..left },
            (Some(row), None, None, Some(left)) if row == left.row => Spot { col: left.col + 1, ..left },
            (Some(row), Some(col), None, Some(left)) if (row, col) == (left.row, left.col + 1) => Spot { col, ..left },
            _ => Spot { low, high: high.unwrap_or(0), place, row: row.unwrap_or(0), col: col.unwrap_or(0) },
        }
    }
}

/// A rectangle of cells that show one part of an image, as placeholders
/// have it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Piece {
    /// The ids of the image and of the place, 0 for any.
    pub image: u32,
    pub place: u32,
    /// The cells of the screen, from the first row and column.
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
    /// The column and row of the box the first of them is.
    pub at: (u32, u32),
}

/// The rectangles of cells `rows` show images on, `text` giving a cell's.
/// Cells side by side that go on from each other are one, and so are rows
/// under each other: an image wholly in sight is drawn at once.
pub(crate) fn pieces<'a>(rows: impl Iterator<Item = &'a [Cell]>, text: impl Fn(&'a Cell) -> &'a str) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    // By the column it begins in, the piece that ends in the row before.
    let mut above: Vec<(usize, usize)> = Vec::new();
    let mut here: Vec<(usize, usize)> = Vec::new();
    for (row, cells) in rows.enumerate() {
        let first = pieces.len();
        let mut left = None;
        for (col, cell) in cells.iter().enumerate() {
            let text = text(cell);
            if !is_placeholder(text) {
                left = None;
                continue;
            }
            let spot = Spot::read(cell, text, left);
            left = Some(spot);
            let image = spot.high << 24 | spot.low;
            match pieces[first..].last_mut() {
                Some(last) if (last.image, last.place) == (image, spot.place) && last.col + last.cols == col && last.at.1 == spot.row && last.at.0 + last.cols as u32 == spot.col => last.cols += 1,
                _ => pieces.push(Piece { image, place: spot.place, row, col, rows: 1, cols: 1, at: (spot.col, spot.row) }),
            }
        }
        // What goes on from the row before is taken into its piece.
        here.clear();
        let mut kept = first;
        for i in first..pieces.len() {
            let piece = pieces[i];
            let over = above.binary_search_by_key(&piece.col, |&(col, _)| col).ok().map(|found| above[found].1);
            let goes_on = over.filter(|&over| {
                let over = &pieces[over];
                (over.image, over.place, over.cols) == (piece.image, piece.place, piece.cols) && over.at.0 == piece.at.0 && over.at.1 + over.rows as u32 == piece.at.1
            });
            match goes_on {
                Some(over) => {
                    pieces[over].rows += 1;
                    here.push((piece.col, over));
                }
                None => {
                    pieces[kept] = piece;
                    here.push((piece.col, kept));
                    kept += 1;
                }
            }
        }
        pieces.truncate(kept);
        std::mem::swap(&mut above, &mut here);
    }
    pieces
}

/// A part of an image shown on a rectangle of cells of a screen.
#[derive(Debug, Clone, Copy)]
pub struct Held<'a> {
    pub image: &'a Image,
    /// The cells it is shown on.
    pub row: usize,
    pub col: usize,
    pub rows: usize,
    pub cols: usize,
    /// The box the whole image is fit in, in columns and rows, and which of
    /// them the first cell here is.
    pub fit: (u32, u32),
    pub at: (u32, u32),
}

impl Held<'_> {
    /// Where the image lies on cells of `cell` pixels, counted from the
    /// left top of the first it is shown on, and what of its pixels is
    /// there: `x`, `y`, width and height each. The whole image is fit in the
    /// middle of its box, its proportions kept, as kitty fits it; none where
    /// only the box's empty edge is in sight.
    pub fn lies(&self, (cw, ch): (f32, f32)) -> Option<([f32; 4], [f32; 4])> {
        let (width, height) = (self.image.width as f32, self.image.height as f32);
        let (across, down) = (self.fit.0 as f32 * cw, self.fit.1 as f32 * ch);
        let by = (across / width).min(down / height);
        let (left, top) = ((across - width * by) / 2., (down - height * by) / 2.);
        let (x, y) = (self.at.0 as f32 * cw, self.at.1 as f32 * ch);
        let (from_x, from_y) = (x.max(left), y.max(top));
        let to_x = (x + self.cols as f32 * cw).min(left + width * by);
        let to_y = (y + self.rows as f32 * ch).min(top + height * by);
        let (w, h) = (to_x - from_x, to_y - from_y);
        (w > 0. && h > 0.).then(|| ([from_x - x, from_y - y, w, h], [(from_x - left) / by, (from_y - top) / by, w / by, h / by]))
    }
}

#[cfg(test)]
mod tests {
    use super::{MARKS, mark};

    #[test]
    fn the_marks_count_from_nought_as_kittys_table_has_them() {
        assert_eq!(MARKS.iter().map(|(first, last)| last - first + 1).sum::<u32>(), 297);
        assert!(MARKS.windows(2).all(|two| two[0].1 < two[1].0));
        for (c, n) in [('\u{305}', 0), ('\u{30d}', 1), ('\u{30e}', 2), ('\u{310}', 3), ('\u{33d}', 5), ('\u{36f}', 29), ('\u{1d244}', 296)] {
            assert_eq!(mark(c), Some(n), "{c:?}");
        }
        assert_eq!((mark('a'), mark('\u{301}'), mark('\u{306}')), (None, None, None));
    }
}
