//! The foot of the box under a step is pulled for more or less of what that
//! printed (0.54): a row for each it is moved by. A double click has it as
//! high as it was at first. What it grows by comes from the chat's program
//! as with a press on its earlier lines, where that has it.

use super::feed::{self, Act, Body, Row};
use super::printed;
use super::view::{Frame, Hit, Talk};

/// How high the part of the box is that is pulled, in points, and the fewest
/// rows it can have.
const HIGH: f64 = 9.;
const LEAST: usize = 2;

/// The box that is pulled: the step, where the pointer took it, and how many
/// rows it had.
#[derive(Debug)]
pub struct Pulled {
    id: String,
    from: f64,
    rows: usize,
}

/// How many rows of what was printed `row` shows, where it is such a box.
fn printed_in(row: &Row) -> Option<usize> {
    let Body::Box { lines, out: Some(_), .. } = &row.body else { return None };
    let rows = lines.iter().filter(|line| line.sign != feed::RAN && line.sign != feed::CUT && line.sign != feed::CUT_SHORT).count();
    (row.part == 1 && rows > LEAST).then_some(rows)
}

/// Whether the point `y` of the row, in points from its top, is on its foot.
pub fn at(row: &Row, y: f64) -> Option<Hit> {
    printed_in(row)?;
    (row.height - HIGH..=row.height).contains(&y).then(|| Hit::Grip(row.id.clone()))
}

impl Talk {
    /// A press on the foot of the box of step `id`: the second in a row has it
    /// as it was at first.
    pub(super) fn takes_grip(&mut self, id: &str, y: f64, clicks: usize) {
        if clicks > 1 {
            self.opened.out.remove(id);
            self.opened.rev += 1;
            self.hold_pressed(&Act::Step(id.to_owned()));
            return;
        }
        let rows = self.built.as_ref().and_then(|(_, built)| built.rows.iter().find(|row| row.id == id && row.part == 1)).and_then(printed_in);
        self.pulled = rows.map(|rows| Pulled { id: id.to_owned(), from: y, rows });
    }

    /// The pointer went to `y`, in pixels, with that box held; whether one is.
    pub(super) fn pulls_grip(&mut self, frame: &Frame, y: f64) -> bool {
        let Some(Pulled { id, from, rows }) = &self.pulled else { return false };
        let by = ((y - from) / frame.scale / printed::row()).round();
        let wanted = (*rows as f64 + by).max(LEAST as f64) as usize;
        let id = id.clone();
        let has = self.opened.out.get(&id).copied().unwrap_or(feed::FIT);
        if has != wanted {
            let asks = wanted > has && self.conv.get(&id).is_some_and(feed::lacks);
            self.opened.out.insert(id.clone(), wanted);
            self.opened.rev += 1;
            self.hold_pressed(&Act::Step(id.clone()));
            if asks {
                self.ask_whole(&id);
            }
        }
        true
    }

    pub(super) fn leaves_grip(&mut self) -> bool {
        self.pulled.take().is_some()
    }
}
