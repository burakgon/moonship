//! The selection, clipboard and notes always use original patch lines.
//! An on-screen row can contain two wrapped fragments or a review note.
use super::{Changes, Kind, diff};
use std::{collections::BTreeMap, ops::Range};

#[derive(Debug, Clone, Copy)]
pub(super) enum Band {
    Full(usize),
    Pair(Option<usize>, Option<usize>),
    Note(usize),
}

#[derive(Default)]
pub(super) struct Display {
    pub bands: Vec<Band>,
    pub side_by_side: bool,
    pub emphasis: Vec<Option<Range<usize>>>,
    positions: Vec<usize>,
    notes: usize,
}

impl Display {
    pub fn at(&self, fragment: usize) -> usize {
        self.positions.get(fragment).copied().unwrap_or(self.bands.len())
    }

    fn push(&mut self, band: Band) {
        let y = self.bands.len();
        match band {
            Band::Full(i) => self.positions[i] = y,
            Band::Pair(old, new) => {
                for i in [old, new].into_iter().flatten() {
                    self.positions[i] = y;
                }
            }
            Band::Note(_) => {}
        }
        self.bands.push(band);
    }

    fn line(&mut self, indices: Range<usize>, context: bool) {
        for i in indices {
            self.push(if context && self.side_by_side {
                Band::Pair(Some(i), Some(i))
            } else {
                Band::Full(i)
            });
        }
    }

    fn pair(&mut self, left: Range<usize>, right: Range<usize>) {
        for n in 0..left.len().max(right.len()) {
            self.push(Band::Pair(
                (n < left.len()).then_some(left.start + n),
                (n < right.len()).then_some(right.start + n),
            ));
        }
    }

    /// Each block of removals is paired with its adjacent additions, one
    /// source line at a time. Pad only the shorter line, never the text.
    fn align(lines: &[diff::Line], rows: &[diff::Row], paired: bool) -> Self {
        let mut display = Self {
            positions: vec![0; rows.len()],
            emphasis: vec![None; lines.len()],
            side_by_side: paired,
            ..Self::default()
        };
        let mut start = Vec::with_capacity(lines.len() + 1);
        for (i, r) in rows.iter().enumerate() {
            if r.from == 0 {
                start.push(i);
            }
        }
        start.push(rows.len());
        let fragments = |i: usize| start[i]..start[i + 1];
        let mut i = 0;
        while i < lines.len() {
            if !matches!(lines[i].kind, Kind::Remove | Kind::Add) {
                display.line(fragments(i), lines[i].kind == Kind::Context);
                i += 1;
                continue;
            }
            let old = i;
            while i < lines.len() && lines[i].kind == Kind::Remove {
                i += 1;
            }
            let new = i;
            while i < lines.len() && lines[i].kind == Kind::Add {
                i += 1;
            }
            if !paired {
                display.line(start[old]..start[i], false);
            }
            for n in 0..(new - old).max(i - new) {
                let a = old + n;
                let b = new + n;
                if a < new && b < i {
                    let (minus, plus) = difference(&lines[a].text, &lines[b].text);
                    display.emphasis[a] = minus;
                    display.emphasis[b] = plus;
                }
                if paired {
                    display.pair(
                        if a < new { fragments(a) } else { 0..0 },
                        if b < i { fragments(b) } else { 0..0 },
                    );
                }
            }
        }
        display
    }

    /// A note follows the last visible fragment of the selected range,
    /// even when the old and new halves wrap to different lengths.
    fn with_notes(&mut self, rows: &[diff::Row], notes: impl Iterator<Item = (usize, usize, usize)>) {
        let mut after: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (i, start, end) in notes {
            let a = rows.partition_point(|r| r.line < start);
            let b = rows.partition_point(|r| r.line <= end);
            if let Some(&y) = self.positions[a..b].iter().max() {
                after.entry(y).or_default().push(i);
            }
        }
        if after.is_empty() {
            return;
        }
        for (i, band) in std::mem::take(&mut self.bands).into_iter().enumerate() {
            self.push(band);
            if let Some(notes) = after.remove(&i) {
                for note in notes {
                    self.push(Band::Note(note));
                }
            }
        }
    }
}

/// Find the smallest changed span without splitting a grapheme. A whole
/// replacement already has the full row tint and needs no second fill.
fn difference(old: &str, new: &str) -> (Option<Range<usize>>, Option<Range<usize>>) {
    if old.len() + new.len() > 8192 || old == new {
        return (None, None);
    }
    let a = vt::graphemes(old).collect::<Vec<_>>();
    let b = vt::graphemes(new).collect::<Vec<_>>();
    let first = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let prefix = a[..first].iter().map(|s| s.len()).sum::<usize>();
    let suffix = a[first..]
        .iter()
        .rev()
        .zip(b[first..].iter().rev())
        .take_while(|(x, y)| x == y)
        .map(|(s, _)| s.len())
        .sum::<usize>();
    if prefix + suffix == 0 {
        return (None, None);
    }
    let part = |s: &str| (prefix < s.len() - suffix).then_some(prefix..s.len() - suffix);
    (part(old), part(new))
}

impl Changes {
    pub(super) fn top_line(&self) -> usize {
        self.display
            .bands
            .iter()
            .skip(self.scroll.max(0.) as usize)
            .find_map(|band| {
                let i = match *band {
                    Band::Full(i) => i,
                    Band::Pair(l, r) => l.or(r)?,
                    Band::Note(_) => return None,
                };
                Some(self.rows[i].line)
            })
            .unwrap_or(0)
    }

    pub(super) fn row_for_line(&self, line: usize) -> usize {
        self.display.at(self.rows.partition_point(|r| r.line < line))
    }

    pub(super) fn prepare(&mut self, columns: usize, paired: bool) {
        if self.columns == columns
            && self.display.side_by_side == paired
            && self.display.notes == self.review.notes.len()
        {
            return;
        }
        let Some(d) = self.diff.as_ref() else { return };
        let line = self
            .resume_at
            .take()
            .filter(|b| b.digest == d.patch.digest)
            .map_or_else(|| self.top_line(), |b| b.line);
        if self.columns != columns {
            self.columns = columns;
            self.rows = diff::wrap(&d.lines, columns);
        }
        let mut display = Display::align(&d.lines, &self.rows, paired);
        display.notes = self.review.notes.len();
        display.with_notes(
            &self.rows,
            self.review.notes.iter().enumerate().filter_map(|(i, n)| {
                (n.source == self.call && n.digest == d.patch.digest && n.file == d.patch.file)
                    .then_some((i, n.start, n.end))
            }),
        );
        self.display = display;
        self.scroll = self.row_for_line(line) as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_only_the_changed_text_without_splitting_cluster_or_suffix() {
        for (a, b, before, after) in [
            ("let x = pink", "let x = blue", "pink", "blue"),
            ("İl: Ada", "İl: Ankara", "d", "nkar"),
            ("👍 good", "👍🏽 good", "👍", "👍🏽"),
            ("ab", "abc", "", "c"),
            ("ababa", "aba", "ba", ""),
        ] {
            let (l, r) = difference(a, b);
            assert_eq!(l.map_or("", |s| &a[s]), before);
            assert_eq!(r.map_or("", |s| &b[s]), after);
        }
    }

    #[test]
    fn a_short_side_does_not_steal_the_next_lines_position() {
        let lines = [
            (Kind::Remove, "one old"),
            (Kind::Remove, "two"),
            (Kind::Add, "1"),
            (Kind::Add, "two new"),
            (Kind::Add, "three"),
            (Kind::Context, "ctx"),
        ]
        .map(|(kind, s)| diff::Line {
            kind,
            old: None,
            new: None,
            text: s.to_owned(),
        });
        let rows = diff::wrap(&lines, 4);
        let mut display = Display::align(&lines, &rows, true);
        display.with_notes(&rows, std::iter::once((0, 0, 0)));
        assert_eq!(display.positions, [0, 1, 3, 0, 3, 4, 5, 6, 7]);
        assert!(matches!(display.bands[2], Band::Note(0)));
        assert!(matches!(display.bands[4], Band::Pair(None, Some(_))));
    }
}
