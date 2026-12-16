//! Track the passage in the message, so a narrower pane or a different
//! display scale does not put a different answer under the reader's eyes.
use super::{Content, Row, Thread, Transcript};

// Question lines share one bubble. Answer lines are separate rows.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Question(usize, usize),
    Heading,
    Answer(usize, usize),
}

pub(in super::super) struct Position {
    receipt: String,
    part: Part,
    inset: f64,
}

impl Row {
    fn part(&self) -> Part {
        match &self.body {
            Content::Question { .. } => Part::Question(0, 0),
            Content::Heading => Part::Heading,
            Content::Answer(l) => Part::Answer(l.source, l.start),
        }
    }
}

impl Transcript {
    fn question_geometry(&self, y: i32) -> (i32, i32) {
        (
            y + (8. * self.scale).round() as i32,
            ((22. * self.scale).round() as i32).max(1),
        )
    }

    pub(super) fn position(&self, thread: &Thread, top: f64) -> Option<Position> {
        let row = self.rows.get(self.rows.partition_point(|r| r.y + r.h <= top as i32))?;
        let (part, y) = match &row.body {
            Content::Question { lines, .. } if !lines.is_empty() => {
                let (first, step) = self.question_geometry(row.y);
                let n = ((top as i32 - first).max(0) / step).min(lines.len() as i32 - 1);
                let line = &lines[n as usize];
                (Part::Question(line.source, line.start), first + n * step)
            }
            _ => (row.part(), row.y),
        };
        Some(Position {
            receipt: thread.turns[row.i].id.clone(),
            part,
            inset: (top - f64::from(y)) / self.scale,
        })
    }

    pub(super) fn offset(&self, thread: &Thread, p: &Position) -> f64 {
        // The host can trim older turns. Never reuse an index for a
        // different message.
        let Some(i) = thread.turns.iter().position(|t| t.id == p.receipt) else {
            return 0.;
        };
        let end = self.rows.partition_point(|r| (r.i, r.part()) <= (i, p.part));
        let Some(row) = self.rows[..end].last() else { return 0. };
        let y = match (&row.body, p.part) {
            (Content::Question { lines, .. }, Part::Question(source, start)) => {
                let (first, step) = self.question_geometry(row.y);
                let end = lines.partition_point(|l| (l.source, l.start) <= (source, start));
                first + end.saturating_sub(1) as i32 * step
            }
            _ => row.y,
        };
        f64::from(y) + p.inset * self.scale
    }
}
