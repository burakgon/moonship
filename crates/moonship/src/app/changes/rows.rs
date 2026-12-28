//! What is chosen, copied and noted are lines of the patch. A row on the
//! screen can hold two pieces of them.
use super::{Kind, diff};
use std::ops::Range;

#[derive(Debug, Clone, Copy)]
pub(super) enum Band {
    Full(usize),
    Pair(Option<usize>, Option<usize>),
}

#[derive(Default)]
pub(super) struct Display {
    pub bands: Vec<Band>,
    pub emphasis: Vec<Option<Range<usize>>>,
    positions: Vec<usize>,
    /// What it was laid out for.
    room: Option<Room>,
}

/// How much goes on a line, whether lines are broken at spaces, and
/// whether there are two columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Room {
    pub columns: usize,
    pub paired: bool,
    pub wrap: bool,
}

impl Display {
    pub fn at(&self, fragment: usize) -> usize {
        self.positions.get(fragment).copied().unwrap_or(self.bands.len())
    }

    pub fn room(&self) -> Option<Room> {
        self.room
    }

    pub fn set_room(&mut self, room: Room) {
        self.room = Some(room);
    }

    /// The band the last row of line `line` is on.
    pub fn last_band(&self, rows: &[diff::Row], line: usize) -> usize {
        let to = rows.partition_point(|row| row.line <= line);
        let from = rows.partition_point(|row| row.line < line);
        (from..to).map(|i| self.at(i)).max().unwrap_or_else(|| self.bands.len().saturating_sub(1))
    }

    /// The first band of line `line`.
    pub fn first_band(&self, rows: &[diff::Row], line: usize) -> usize {
        let from = rows.partition_point(|row| row.line < line);
        let to = rows.partition_point(|row| row.line <= line);
        (from..to).map(|i| self.at(i)).min().unwrap_or(0)
    }

    /// How many bands hold the first `lines` changed lines of a file.
    pub fn bands_for_first(&self, diff: &diff::Diff, rows: &[diff::Row], lines: usize) -> usize {
        let mut seen = 0;
        for (at, line) in diff.lines.iter().enumerate() {
            if matches!(line.kind, Kind::Add | Kind::Remove) {
                seen += 1;
                if seen == lines {
                    return (self.last_band(rows, at) + 1).min(self.bands.len());
                }
            }
        }
        self.bands.len()
    }

    /// The line a band shows, the first of two.
    pub fn line_of(&self, rows: &[diff::Row], band: usize) -> Option<usize> {
        match *self.bands.get(band)? {
            Band::Full(i) => rows.get(i).map(|row| row.line),
            Band::Pair(before, after) => rows.get(before.or(after)?).map(|row| row.line),
        }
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
        }
        self.bands.push(band);
    }

    fn line(&mut self, indices: Range<usize>, both: bool) {
        for i in indices {
            self.push(if both { Band::Pair(Some(i), Some(i)) } else { Band::Full(i) });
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
    pub fn align(diff: &diff::Diff, rows: &[diff::Row], paired: bool) -> Self {
        let lines = &diff.lines;
        let mut display = Self {
            positions: vec![0; rows.len()],
            emphasis: vec![None; lines.len()],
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
            if diff.silent(i) {
                let next = display.bands.len();
                display.positions[fragments(i)].fill(next);
                i += 1;
                continue;
            }
            if !matches!(lines[i].kind, Kind::Remove | Kind::Add) {
                display.line(fragments(i), paired && lines[i].kind == Kind::Context);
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
}

/// Find the smallest changed span without splitting a grapheme. Lines with
/// little in common are different lines: the tint of the row says that.
pub(in crate::app) fn difference(old: &str, new: &str) -> (Option<Range<usize>>, Option<Range<usize>>) {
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
    let written = |text: &str| text.chars().filter(|c| !c.is_whitespace()).count();
    let common = written(&old[..prefix]) + written(&old[old.len() - suffix..]);
    if common * 3 < written(old).max(written(new)) {
        return (None, None);
    }
    let part = |s: &str| (prefix < s.len() - suffix).then_some(prefix..s.len() - suffix);
    (part(old), part(new))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_only_the_changed_text_without_splitting_cluster_or_suffix() {
        for (a, b, before, after) in [
            ("    let step = self.panes[2].measure();", "    for pane in &mut self.panes {", "", ""),
            ("    draw(a, b);", "    paint(a, b);", "draw", "paint"),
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
        let file = crate::review::File { path: "a".into(), from: None, status: 'M', staged: false };
        let text = "new file mode 100644\n@@ -1,3 +1,4 @@\n-one old\n-two\n+1\n+two new\n+three\n ctx\n".into();
        let diff = diff::Diff::read(crate::review::Patch { file, text, digest: [0; 32] }).unwrap();
        let rows = diff::wrap(&diff.lines[..], 4, true);
        let display = Display::align(&diff, &rows, true);
        // The row of each piece. What Git says first has none of its own.
        let places = |display: &Display, line| (0..rows.len()).filter(|&i| rows[i].line == line).map(|i| display.at(i)).collect::<Vec<_>>();
        assert_eq!((places(&display, 0)[0], places(&display, 2), places(&display, 4)), (0, vec![0, 1], vec![0]));
        assert_eq!(display.last_band(&rows, 2), 1);
    }
}
