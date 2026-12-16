//! What is chosen, copied and noted are lines of the patch. A row on the
//! screen can hold two pieces of them, or a piece of a note.
use super::{Changes, Kind, diff, notes::Note};
use crate::app::{glyphs::Style, multiline::wrap};
use std::{collections::BTreeMap, ops::Range};

/// How many rows of a long note are in sight.
const NOTE: usize = 6;

#[derive(Debug, Clone, Copy)]
pub(super) enum Band {
    Full(usize),
    Pair(Option<usize>, Option<usize>),
    /// Which note, and which row of it.
    Note(usize, usize),
}

#[derive(Default)]
pub(super) struct Display {
    pub bands: Vec<Band>,
    pub emphasis: Vec<Option<Range<usize>>>,
    /// The rows of each note as they are written.
    pub notes: Vec<Vec<String>>,
    positions: Vec<usize>,
    /// What it was laid out for.
    room: Option<Room>,
}

/// How much goes on a line, whether there are two columns, and which version
/// of the notes it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Room {
    pub columns: usize,
    pub paired: bool,
    pub notes: f64,
    pub edition: u64,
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
            Band::Note(..) => {}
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
    fn align(diff: &diff::Diff, rows: &[diff::Row], paired: bool) -> Self {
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

    /// A note follows the last row of its lines, also where the two halves
    /// are of different heights. One whose lines went comes first.
    fn with_notes<'a>(&mut self, rows: &[diff::Row], notes: impl Iterator<Item = (usize, &'a Note)>, room: f64) {
        let mut after: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
        for (i, note) in notes {
            let first = rows.partition_point(|row| row.line < note.start);
            let last = rows.partition_point(|row| row.line <= note.end);
            let place = self.positions.get(first..last).filter(|_| !note.lost).and_then(|rows| rows.iter().max().copied());
            after.entry(place).or_default().push(i);
            let mut lines: Vec<String> = wrap(&note.body, room.max(40.), |text| Style::Message.wide(text))
                .into_iter()
                .map(|row| note.body[row].trim_end().to_owned())
                .collect();
            if lines.len() > NOTE {
                lines.truncate(NOTE);
                lines[NOTE - 1].push('…');
            }
            self.notes.resize(self.notes.len().max(i + 1), Vec::new());
            self.notes[i] = lines;
        }
        if after.is_empty() {
            return;
        }
        let bands = std::mem::take(&mut self.bands).into_iter().map(Some);
        for (i, band) in std::iter::once(None).chain(bands).enumerate() {
            if let Some(band) = band {
                self.push(band);
            }
            for note in after.remove(&i.checked_sub(1)).unwrap_or_default() {
                for row in 0..self.notes[note].len() {
                    self.push(Band::Note(note, row));
                }
            }
        }
    }
}

/// Find the smallest changed span without splitting a grapheme. Lines with
/// little in common are different lines: the tint of the row says that.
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
    let written = |text: &str| text.chars().filter(|c| !c.is_whitespace()).count();
    let common = written(&old[..prefix]) + written(&old[old.len() - suffix..]);
    if common * 3 < written(old).max(written(new)) {
        return (None, None);
    }
    let part = |s: &str| (prefix < s.len() - suffix).then_some(prefix..s.len() - suffix);
    (part(old), part(new))
}

impl Changes {
    /// The line at the top of what is in sight.
    pub(super) fn top_line(&self) -> usize {
        let at = |band: &Band| match *band {
            Band::Full(i) => Some(i),
            Band::Pair(before, after) => before.or(after),
            Band::Note(..) => None,
        };
        let row = self.display.bands.iter().skip(self.scroll.max(0.) as usize).find_map(at);
        row.map_or(0, |i| self.rows[i].line)
    }

    /// The first and the last row of lines.
    pub(super) fn rows_of(&self, first: usize, last: usize) -> (usize, usize) {
        let from = self.rows.partition_point(|row| row.line < first);
        let to = self.rows.partition_point(|row| row.line <= last);
        let places = (from..to).map(|i| self.display.at(i));
        (places.clone().min().unwrap_or(0), places.max().unwrap_or(0))
    }

    pub(super) fn prepare(&mut self, room: Room) {
        if self.display.room == Some(room) {
            return;
        }
        let Some(diff) = self.diff.clone() else { return };
        let line = self.resume.take().unwrap_or_else(|| self.top_line());
        if self.display.room.is_none_or(|before| before.columns != room.columns) {
            self.rows = diff::wrap(&diff.lines, room.columns);
        }
        let mut display = Display::align(&diff, &self.rows, room.paired);
        display.room = Some(room);
        display.with_notes(&self.rows, self.notes_here(), room.notes);
        self.display = display;
        self.scroll = self.rows_of(line, line).0 as f64 + self.scroll.fract();
    }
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
        let rows = diff::wrap(&diff.lines[..], 4);
        let mut display = Display::align(&diff, &rows, true);
        // The row of each piece. What Git says first has none of its own.
        let places = |display: &Display, line| (0..rows.len()).filter(|&i| rows[i].line == line).map(|i| display.at(i)).collect::<Vec<_>>();
        let note = |start, lost| Note { start, end: start, lost, body: "Why?\nAnd how?".into(), ..Note::default() };
        assert_eq!((places(&display, 0)[0], places(&display, 2), places(&display, 4)), (0, vec![0, 1], vec![0]));
        display.with_notes(&rows, [(0, &note(2, false)), (1, &note(5, true))].into_iter(), 400.);
        assert_eq!((places(&display, 2), places(&display, 4)), (vec![2, 3], vec![2]));
        assert!(matches!(display.bands[..6], [Band::Note(1, 0), Band::Note(1, 1), Band::Pair(Some(_), Some(_)), Band::Pair(Some(_), None), Band::Note(0, 0), Band::Note(0, 1)]), "{:?}", display.bands);
        assert_eq!(display.notes[0], ["Why?", "And how?"]);
        let long = Note { body: "word ".repeat(400), ..note(2, false) };
        let mut display = Display::align(&diff, &rows, false);
        display.with_notes(&rows, std::iter::once((0, &long)), 120.);
        assert!(display.notes[0].len() == NOTE && display.notes[0][NOTE - 1].ends_with('…'));
    }
}
