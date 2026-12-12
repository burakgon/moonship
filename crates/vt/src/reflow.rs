//! A main screen's lines laid out anew at another width, as printing them
//! there would: a row, then the rows autowrap continued it on.

use crate::{Cell, Row};

/// A place on a screen: its row, and its column, one past the last for a
/// pending wrap.
pub(crate) type Place = (usize, usize);

/// `rows` wrapped anew at `cols` columns, each line from its start; each of
/// `places` keeps its place in its line, a place past the line's text its
/// distance from the line's start.
pub(crate) fn reflow(rows: &[Row], cols: usize, places: &mut [Place]) -> Vec<Row> {
    let given = places.to_vec();
    let mut out = Vec::with_capacity(rows.len());
    let mut first = 0;
    while first < rows.len() {
        let mut last = first;
        while last + 1 < rows.len() && rows[last].last().is_some_and(Cell::wrapped) {
            last += 1;
        }
        // The line's cells, and where among them each place on it falls.
        let mut cells = Vec::new();
        let mut at = Vec::new();
        for (r, row) in rows.iter().enumerate().take(last + 1).skip(first) {
            at.extend(given.iter().enumerate().filter(|(_, place)| place.0 == r).map(|(i, place)| (i, cells.len() + place.1)));
            let taken = match r < last {
                // A spacer is no part of the text.
                true => row.len() - usize::from(row.last().is_some_and(|end| end.spacer_before(rows[r + 1].first()))),
                false => row.iter().rposition(|cell| *cell != Cell::BLANK).map_or(0, |end| end + 1),
            };
            cells.extend(row[..taken].iter().map(|cell| cell.unwrapped()));
        }
        let reach = at.iter().map(|&(_, offset)| offset).max().unwrap_or(0);
        if cells.len() < reach {
            cells.resize(reach, Cell::BLANK);
        }
        let (wrapped, placed) = wrap(&cells, cols, &at);
        for (&(i, _), (row, col)) in at.iter().zip(placed) {
            places[i] = (out.len() + row, col);
        }
        out.extend(wrapped.into_iter().map(Row::from));
        first = last + 1;
    }
    out
}

/// The cells of a line laid out in rows of `cols` columns, as printing them
/// with autowrap would: a wide cluster that does not fit at the end of a row
/// goes whole to the next, leaving a spacer, and on a screen one column wide
/// nowhere. With where the cells at `at`'s offsets go; an offset at the
/// line's end goes after its last cell, a pending wrap if that row is full.
fn wrap(cells: &[Cell], cols: usize, at: &[(usize, usize)]) -> (Vec<Vec<Cell>>, Vec<Place>) {
    let mut rows = vec![Vec::with_capacity(cols)];
    let mut placed = vec![(0, 0); at.len()];
    let mut i = 0;
    while i < cells.len() {
        // A wide cluster's two halves go together.
        let unit = if cells[i].width() == 2 { 2 } else { 1 };
        if unit > cols {
            i += unit;
            continue;
        }
        let full = rows.last().is_some_and(|row| row.len() + unit > cols);
        if full {
            let row = rows.last_mut().expect("a row");
            match row.len() < cols {
                true => row.push(Cell::BLANK.ending_wrapped()),
                false => {
                    let last = row.len() - 1;
                    row[last] = row[last].ending_wrapped();
                }
            }
            rows.push(Vec::with_capacity(cols));
        }
        let (row, col) = (rows.len() - 1, rows[rows.len() - 1].len());
        for (k, &(_, offset)) in at.iter().enumerate() {
            if (i..i + unit).contains(&offset) {
                placed[k] = (row, col + offset - i);
            }
        }
        rows[row].extend_from_slice(&cells[i..(i + unit).min(cells.len())]);
        i += unit;
    }
    let (row, col) = (rows.len() - 1, rows[rows.len() - 1].len());
    for (k, &(_, offset)) in at.iter().enumerate() {
        if offset >= cells.len() {
            placed[k] = (row, col);
        }
    }
    for row in &mut rows {
        row.resize(cols, Cell::BLANK);
    }
    (rows, placed)
}
