//! Git's markers in a text. A file in conflict is resolved in the editor:
//! each side's lines are coloured there, and it opens at the first of them.
use super::editor::Editor;

/// As the line a file is opened at: the first of its conflicts.
pub const FIRST: usize = 0;

/// A conflict as Git writes it into a file, by its lines from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conflict {
    /// `<<<<<<<`, over our side's lines.
    start: usize,
    /// `|||||||`, over what both sides began from, where Git writes that.
    base: Option<usize>,
    /// `=======`, over their side's lines.
    middle: usize,
    /// `>>>>>>>`, under them.
    end: usize,
}

/// Whose a line of a conflict is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Ours,
    Theirs,
    Neither,
}

/// How long a line of `mark`s is that Git could have written: seven or
/// more, then the line's end or a space and a name.
fn marker(line: &str, mark: u8) -> Option<usize> {
    let count = line.bytes().take_while(|&b| b == mark).count();
    (count >= 7 && line.as_bytes().get(count).is_none_or(|&b| b == b' ')).then_some(count)
}

/// The conflicts of a text whose lines start at `lines`. One that does not
/// end, or whose markers are not all as long, is text.
pub(super) fn of(text: &str, lines: &[usize]) -> Vec<Conflict> {
    let mut found: Vec<Conflict> = Vec::new();
    // Most texts have none: only what looks like a start is read further.
    for (at, _) in text.match_indices("<<<<<<<") {
        let Ok(start) = lines.binary_search(&at) else { continue };
        if found.last().is_some_and(|last| last.end >= start) {
            continue;
        }
        let line = |n: usize| text[lines[n]..].split('\n').next().unwrap_or_default();
        let Some(long) = marker(line(start), b'<') else { continue };
        let is = |n: usize, mark: u8| marker(line(n), mark) == Some(long);
        let (mut base, mut middle) = (None, None);
        for n in start + 1..lines.len() {
            if is(n, b'<') {
                break;
            }
            match middle {
                None if base.is_none() && is(n, b'|') => base = Some(n),
                None if is(n, b'=') => middle = Some(n),
                Some(middle) if is(n, b'>') => {
                    found.push(Conflict { start, base, middle, end: n });
                    break;
                }
                _ => {}
            }
        }
    }
    found
}

/// Whose line `line` is, and whether it is one of Git's markers: each
/// side's name stands in the marker beside its lines.
pub(super) fn at(conflicts: &[Conflict], line: usize) -> Option<(Side, bool)> {
    let one = conflicts.get(conflicts.partition_point(|one| one.end < line))?;
    if line < one.start {
        return None;
    }
    let side = match line {
        _ if line < one.base.unwrap_or(one.middle) => Side::Ours,
        _ if line > one.middle => Side::Theirs,
        _ => Side::Neither,
    };
    Some((side, [Some(one.start), one.base, Some(one.middle), Some(one.end)].contains(&Some(line))))
}

impl Editor {
    /// Puts the caret at the first conflict, unless it is in one, and brings
    /// that into sight. Whether there is one.
    pub fn show_conflict(&mut self) -> bool {
        let Some(first) = self.conflicts.first().copied() else { return false };
        if at(&self.conflicts, self.line(self.field.cursor)).is_none() {
            self.goto(first.start + 1);
        }
        (self.reveal, self.center) = (true, true);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<Conflict> {
        let lines: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect();
        of(text, &lines)
    }

    #[test]
    fn conflicts_are_found_by_git_s_markers_and_a_line_that_only_looks_like_one_is_text() {
        let two = "a\n<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> main\nb\n<<<<<<< HEAD\n||||||| 1a2b3c4\nbase\n=======\n>>>>>>> main";
        assert_eq!(found(two), [
            Conflict { start: 1, base: None, middle: 3, end: 5 },
            Conflict { start: 7, base: Some(8), middle: 10, end: 11 },
        ]);
        let told: Vec<_> = (0..12).map(|line| at(&found(two), line)).collect();
        use Side::*;
        assert_eq!(told, [
            None, Some((Ours, true)), Some((Ours, false)), Some((Neither, true)), Some((Theirs, false)), Some((Theirs, true)),
            None, Some((Ours, true)), Some((Neither, true)), Some((Neither, false)), Some((Neither, true)), Some((Theirs, true)),
        ]);
        // As long as the repository asks for: a shorter line in it is text.
        let long = "<<<<<<<<< HEAD\nTitle\n=======\n=========\ntheirs\n>>>>>>>>> main\n";
        assert_eq!(found(long), [Conflict { start: 0, base: None, middle: 3, end: 5 }]);
        // Another start before its end: the first one was text.
        let twice = "<<<<<<< a\n<<<<<<< b\n=======\n>>>>>>> c\n";
        assert_eq!(found(twice), [Conflict { start: 1, base: None, middle: 2, end: 3 }]);
        for text in ["", "=======\n", "<<<<<<< HEAD\nours\n=======\n", " <<<<<<< a\n=======\n>>>>>>> b\n", "<<<<<<<a\n=======\n>>>>>>> b\n", "<<<<<<\n======\n>>>>>>\n"] {
            assert_eq!(found(text), [], "{text:?}");
        }
    }

    /// Where it was scrolled away, and with the caret where it was.
    #[test]
    fn the_conflict_the_caret_is_in_is_shown_again() {
        let text = format!("{}<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> main\n{}", "a\n".repeat(40), "b\n".repeat(40));
        let doc = crate::review::files::Document { path: "a.txt".into(), text, revision: [5; 32], crlf: false, editable: true, created: 0 };
        let mut editor = Editor::new(doc, FIRST);
        let in_sight = |editor: &mut Editor| {
            editor.fit(96, 10.);
            (editor.top..editor.top + 10.).contains(&(editor.line(editor.field.cursor) as f64))
        };
        assert!(in_sight(&mut editor) && editor.line(editor.field.cursor) == 40);
        editor.goto(42);
        let caret = editor.field.cursor;
        assert!(in_sight(&mut editor));
        editor.scroll(-100., 10.);
        assert!(!in_sight(&mut editor));
        assert!(editor.show_conflict() && in_sight(&mut editor));
        assert_eq!(editor.field.cursor, caret);
    }
}
