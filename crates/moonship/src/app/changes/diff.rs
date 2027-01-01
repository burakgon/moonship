//! A patch as lines. However a line is wrapped on screen, it is chosen,
//! copied and sent whole.
use crate::review::Patch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Hunk,
    Add,
    Remove,
    Context,
    Info,
}

#[derive(Debug)]
pub struct Line {
    pub kind: Kind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
}

/// What a line is told by after the file around it changed: its text, and
/// whether it is one that went. Added once, it is a line like the others.
pub(super) type Trace = (bool, String);

impl Line {
    pub fn trace(&self) -> Trace {
        (self.kind == Kind::Remove, self.text.clone())
    }

    fn is(&self, (went, text): &Trace) -> bool {
        (self.kind == Kind::Remove) == *went && self.text == *text
    }

    /// Whether two lines say the same: headings do, whatever they count.
    fn alike(&self, other: &Line) -> bool {
        (self.kind == Kind::Hunk) == (other.kind == Kind::Hunk) && (self.kind == Kind::Hunk || (self.kind == Kind::Remove) == (other.kind == Kind::Remove) && self.text == other.text)
    }

    /// What a heading says beside the numbers: the function it is in.
    pub fn heading(&self) -> &str {
        self.text.split_once(" @@").map_or("", |(_, context)| context.trim())
    }
}

#[derive(Debug)]
pub struct Diff {
    pub patch: Patch,
    pub lines: Vec<Line>,
    pub plus: usize,
    pub minus: usize,
    pub hunks: Vec<usize>,
}

pub(super) use crate::app::text_field::visible;

fn start(range: &str, prefix: char) -> Option<u32> {
    range.strip_prefix(prefix)?.split(',').next()?.parse().ok()
}

/// How many lines on either side of some tell where these are.
const AROUND: usize = 3;

impl Diff {
    /// One of the patches a page is given, as GitHub printed it.
    pub(super) fn of_given(patch: &Patch) -> Result<Self, &'static str> {
        let binary = || patch.text.lines().any(|line| line.starts_with("Binary files "));
        Self::read(Patch { file: patch.file.clone(), text: patch.text.clone(), digest: patch.digest }).map_err(|reason| if binary() { "A binary file, not shown" } else { reason })
    }

    pub fn read(patch: Patch) -> Result<Self, &'static str> {
        let (mut plus, mut minus) = (0, 0);
        let (mut old, mut new) = (0u32, 0u32);
        let mut lines = Vec::new();
        let mut hunks = Vec::new();
        for raw in patch.text.split_terminator('\n') {
            if lines.len() >= 50000 || raw.len() > 32768 {
                return Err("This change is too large to lay out. Review it in Git.");
            }
            let mut line = Line {
                kind: Kind::Info,
                old: None,
                new: None,
                text: String::new(),
            };
            let content = if let Some(head) = raw.strip_prefix("@@ ") {
                let mut ranges = head.split(' ');
                let invalid = "Invalid line numbers in this change.";
                old = start(ranges.next().ok_or(invalid)?, '-').ok_or(invalid)?;
                new = start(ranges.next().ok_or(invalid)?, '+').ok_or(invalid)?;
                if ranges.next() != Some("@@") {
                    return Err(invalid);
                }
                line.kind = Kind::Hunk;
                hunks.push(lines.len());
                raw
            } else if hunks.is_empty() {
                if raw.starts_with("diff --git ")
                    || raw.starts_with("index ")
                    || raw.starts_with("--- ")
                    || raw.starts_with("+++ ")
                {
                    continue;
                }
                raw
            } else if let Some(t) = raw.strip_prefix('+') {
                line.kind = Kind::Add;
                line.new = Some(new);
                new = new.saturating_add(1);
                plus += 1;
                t
            } else if let Some(t) = raw.strip_prefix('-') {
                line.kind = Kind::Remove;
                line.old = Some(old);
                old = old.saturating_add(1);
                minus += 1;
                t
            } else if let Some(t) = raw.strip_prefix(' ') {
                line.kind = Kind::Context;
                line.new = Some(new);
                line.old = Some(old);
                old = old.saturating_add(1);
                new = new.saturating_add(1);
                t
            } else {
                raw
            };
            line.text = visible(content);
            lines.push(line);
        }
        if lines.is_empty() {
            return Err("Nothing to display. Refresh changes.");
        }
        Ok(Self {
            patch,
            lines,
            plus,
            minus,
            hunks,
        })
    }

    /// Whether a line is left out of sight: what Git says of the file as a
    /// whole stands above it, and lines from the first one on need no
    /// heading.
    pub fn silent(&self, at: usize) -> bool {
        const FACTS: [&str; 8] = [
            "new file mode",
            "deleted file mode",
            "similarity index",
            "dissimilarity index",
            "rename from",
            "rename to",
            "copy from",
            "copy to",
        ];
        let line = &self.lines[at];
        match line.kind {
            Kind::Info => FACTS.iter().any(|fact| line.text.starts_with(fact)),
            Kind::Hunk => self.lines.get(at + 1).is_some_and(|next| next.old.or(next.new) == Some(1) && next.new.is_none_or(|new| new == 1)),
            _ => false,
        }
    }

    /// Where the same lines are now, nearest to where they were.
    pub fn find(&self, wanted: &[Trace], near: usize) -> Option<usize> {
        let last = self.lines.len().checked_sub(wanted.len())?;
        let same = |at: &usize| wanted.iter().zip(&self.lines[*at..]).all(|(old, new)| new.is(old));
        (0..=last).filter(same).min_by_key(|at| at.abs_diff(near))
    }

    /// Where lines `first` to `last` of `before`, a diff of the same file, are
    /// in this one. What begins and ends the same in both stays where it is
    /// from there. Between two changes it is the lines that read alike and
    /// have the most of the same ones around them, then the nearest; a brace
    /// is the one it was only where words beside it are the same too.
    pub fn moved(&self, before: &Diff, first: usize, last: usize) -> Option<usize> {
        let wanted = before.lines.get(first..=last)?;
        let alike = |(new, old): &(&Line, &Line)| new.alike(old);
        let head = self.lines.iter().zip(&before.lines).take_while(alike).count();
        if last < head {
            return Some(first);
        }
        let foot = self.lines.iter().rev().zip(before.lines.iter().rev()).take_while(alike).count();
        let left = before.lines.len() - first;
        if left <= foot {
            return Some(self.lines.len() - left);
        }
        let around = |at: usize| {
            let above = self.lines[..at].iter().rev().zip(before.lines[..first].iter().rev()).take(AROUND).take_while(alike);
            let below = self.lines[at + wanted.len()..].iter().zip(&before.lines[last + 1..]).take(AROUND).take_while(alike);
            above.chain(below).map(|(_, line)| line)
        };
        let says = |line: &Line| line.kind != Kind::Hunk && line.text.contains(char::is_alphanumeric);
        let reads = |diff: &Diff| -> Vec<usize> {
            let Some(most) = diff.lines.len().checked_sub(wanted.len()) else { return Vec::new() };
            (0..=most).filter(|at| diff.lines[*at..].iter().zip(wanted).all(|(line, old)| line.alike(old))).collect()
        };
        let there = reads(self);
        let at = there.iter().copied().max_by_key(|at| (around(*at).count(), std::cmp::Reverse(at.abs_diff(first))))?;
        let known = around(at).any(says) || around(at).count() * 2 >= first.min(AROUND) + (before.lines.len() - 1 - last).min(AROUND);
        let alone = || there.len() == 1 && wanted.iter().any(says) && reads(before).len() == 1;
        (known || alone()).then_some(at)
    }

    // A diff skips unchanged lines between hunks. Never describe that
    // discontinuity as if the user had selected the intervening code.
    pub fn extend(&self, anchor: usize, to: usize) -> usize {
        let i = self.hunks.partition_point(|&h| h <= anchor);
        if i == 0 || self.lines[anchor].kind == Kind::Hunk {
            return anchor;
        }
        let last = self.hunks.get(i).copied().unwrap_or(self.lines.len()) - 1;
        crate::between(to, self.hunks[i - 1] + 1, last)
    }

    /// The lines some chosen ones stand for: a heading for all that are
    /// under it.
    fn meant(&self, first: usize, last: usize) -> (usize, usize) {
        if self.lines[first].kind != Kind::Hunk {
            return (first, last);
        }
        let next = self.hunks.partition_point(|&at| at <= first);
        let end = self.hunks.get(next).copied().unwrap_or(self.lines.len());
        ((first + 1).min(end - 1), end - 1)
    }

    /// The last line of the file among some chosen. What Git says of one,
    /// that no newline ends it, is no line of the file: it is said of the
    /// one before it.
    pub(super) fn numbered(&self, first: usize, last: usize) -> Option<usize> {
        let (_, last) = self.meant(first, last);
        self.lines[..=last].iter().rposition(|line| line.new.or(line.old).is_some())
    }

    /// Where the line stands that has this number in the file as it is now,
    /// or, for `old`, as it was before the change.
    pub fn at_number(&self, number: u32, old: bool) -> Option<usize> {
        self.lines.iter().position(|line| if old { line.old } else { line.new } == Some(number))
    }

    /// The first line of the file in it: none where only its mode or its
    /// name changed.
    pub(super) fn first_numbered(&self) -> Option<usize> {
        self.lines.iter().position(|line| line.new.or(line.old).is_some())
    }

    /// Lines for an Agent: their place, and they themselves as a quote.
    pub fn selection(&self, first: usize, last: usize) -> Result<(String, String), &'static str> {
        let number = |line: &Line| match (line.new, line.old) {
            (Some(new), _) => format!("#{new}"),
            (None, Some(old)) => format!("#{old} (old)"),
            (None, None) => String::new(),
        };
        let end = self.numbered(first, last);
        let (first, last) = self.meant(first, last);
        let to = end.map(|end| number(&self.lines[end])).unwrap_or_default();
        let from = Some(number(&self.lines[first])).filter(|from| !from.is_empty()).unwrap_or_else(|| to.clone());
        let place = if from == to { from } else { format!("{from}–{to}") };
        // Each line with its sign, as the agent reads them in a diff's
        // fence: which went and which came is part of what is asked.
        let mut text = String::new();
        for line in &self.lines[first..=last] {
            let mark = match line.kind {
                Kind::Add => "+",
                Kind::Remove => "-",
                Kind::Context => " ",
                _ => "",
            };
            text.push_str(&format!("> {mark}{}\n", line.text));
            if text.len() > crate::consult::QUESTION - 1024 {
                return Err("That is too much for one message. Choose fewer lines.");
            }
        }
        Ok((format!("{}{place}", visible(&self.patch.file.path)), text))
    }

    /// The same lines as they are in the file.
    pub fn plain(&self, first: usize, last: usize) -> String {
        let lines: Vec<_> = self.lines[first..=last].iter().filter(|line| line.kind != Kind::Hunk).map(|line| line.text.as_str()).collect();
        lines.join("\n")
    }

    /// How many digits its largest line number has.
    pub fn digits(&self) -> usize {
        let most = self.lines.iter().rev().take(4).filter_map(|line| line.new.max(line.old)).max().unwrap_or(0);
        most.max(1).ilog10() as usize + 1
    }
}

#[derive(Debug)]
pub(super) struct Row {
    pub line: usize,
    pub from: usize,
    pub to: usize,
}

/// Rows of lines `width` cells wide. Broken, a line breaks after its last
/// space that fits, and only where it has none in the row, in a word; not
/// broken, a line is one row however long it is.
pub(super) fn wrap(lines: &[Line], width: usize, broken: bool) -> Vec<Row> {
    let width = width.max(2);
    let mut rows = Vec::with_capacity(lines.len());
    for (line, part) in lines.iter().enumerate() {
        if part.kind == Kind::Hunk || !broken {
            rows.push(Row { line, from: 0, to: part.text.len() });
            continue;
        }
        // The row begins at `start`; `space` is the end of its last space.
        let (mut start, mut n, mut cells) = (0, 0, 0);
        let mut space: Option<(usize, usize)> = None;
        for segment in vt::graphemes(&part.text) {
            let w = vt::cluster_width(segment).max(1);
            if cells + w > width {
                match space.filter(|&(at, _)| at > start) {
                    Some((at, before)) => {
                        rows.push(Row { line, from: start, to: at });
                        start = at;
                        cells -= before;
                    }
                    None => {
                        rows.push(Row { line, from: start, to: n });
                        start = n;
                        cells = 0;
                    }
                }
                space = None;
            }
            cells += w;
            n += segment.len();
            if segment == " " || segment == "\t" {
                space = Some((n, cells));
            }
        }
        rows.push(Row { line, from: start, to: n });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff(text: &str) -> Diff {
        let file = crate::review::File { path: "src/app.rs".into(), from: None, status: 'M', staged: false };
        Diff::read(Patch { file, digest: [0; 32], text: text.into() }).unwrap()
    }

    #[test]
    fn a_wrapped_line_stays_whole_and_hunks_keep_both_line_numbers() {
        let diff = diff("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -3,2 +3,2 @@ fn main() {\n-previous\n+new 你好 ✏️\n one\n@@ -17 +18 @@\n-old\n+next\n");
        assert_eq!(diff.hunks, [0, 4]);
        assert_eq!((diff.extend(2, 6), diff.extend(6, 0), diff.extend(4, 5)), (3, 5, 4));
        assert_eq!((diff.plus, diff.minus, diff.digits()), (2, 2, 2));
        assert_eq!((diff.lines[1].old, diff.lines[3].new, diff.lines[6].new), (Some(3), Some(4), Some(18)));
        assert_eq!((diff.lines[0].heading(), diff.lines[4].heading()), ("fn main() {", ""));
        let rows = wrap(&diff.lines, 5, true);
        let combined = rows.iter().filter(|r| r.line == 2).map(|r| &diff.lines[2].text[r.from..r.to]).collect::<String>();
        assert_eq!(combined, "new 你好 ✏️");
        assert!(!visible("x\u{202e}\n").contains('\u{202e}'));
        // Broken at a space, never in a word that has room on the next row.
        let words = self::diff("@@ -1 +1 @@\n+the orbits of moons\n");
        let rows = wrap(&words.lines, 12, true);
        let parts: Vec<&str> = rows.iter().filter(|r| r.line == 1).map(|r| &words.lines[1].text[r.from..r.to]).collect();
        assert_eq!(parts, ["the orbits ", "of moons"]);
        assert_eq!(wrap(&words.lines, 12, false).len(), 2);
    }

    #[test]
    fn an_agent_gets_the_place_and_a_person_copies_the_code() {
        let diff = diff("@@ -3,2 +3,2 @@\n-previous\n+new\n one\n@@ -17 +18 @@\n-old\n+next\n");
        assert_eq!(diff.selection(1, 2).unwrap(), ("src/app.rs#3 (old)–#3".into(), "> -previous\n> +new\n".into()));
        assert_eq!(diff.selection(2, 2).unwrap().0, "src/app.rs#3");
        // A heading stands for its lines, and for those alone.
        assert_eq!(diff.selection(0, 0).unwrap().1, "> -previous\n> +new\n>  one\n");
        assert_eq!(diff.selection(4, 4).unwrap().0, "src/app.rs#17 (old)–#18");
        assert_eq!(diff.plain(1, 4), "previous\nnew\none");
    }

    #[test]
    fn what_git_says_of_a_missing_newline_has_the_place_of_the_line_before_it() {
        let diff = diff("@@ -1,2 +1,2 @@\n one\n-two\n\\ No newline at end of file\n+three\n\\ No newline at end of file\n");
        assert_eq!(diff.selection(0, 0).unwrap().0, "src/app.rs#1–#2");
        assert_eq!(diff.selection(3, 3).unwrap().0, "src/app.rs#2 (old)");
        assert_eq!(diff.selection(5, 5).unwrap(), ("src/app.rs#2".into(), "> \\ No newline at end of file\n".into()));
        assert_eq!((diff.numbered(0, 0), diff.numbered(3, 3), diff.numbered(4, 5)), (Some(4), Some(2), Some(4)));
        // Before the first change nothing is a line of the file.
        let mode = self::diff("old mode 100644\nnew mode 100755\n@@ -1 +1 @@\n-a\n+b\n");
        assert_eq!((mode.selection(0, 0).unwrap().0, mode.numbered(0, 1), mode.first_numbered()), ("src/app.rs".into(), None, Some(3)));
    }

    #[test]
    fn what_git_says_of_the_whole_file_is_no_line_of_it() {
        let new = diff("diff --git a/a b/a\nnew file mode 100644\nindex 0..1\n--- /dev/null\n+++ b/a\n@@ -0,0 +1,2 @@\n+one\n+two\n\\ No newline at end of file\n");
        let silent = |diff: &Diff| (0..diff.lines.len()).filter(|&at| diff.silent(at)).collect::<Vec<_>>();
        assert_eq!(silent(&new), [0, 1]);
        assert_eq!(silent(&diff("@@ -1,2 +1,2 @@\n-old\n+new\n same\n@@ -9 +9 @@\n-a\n+b\n")), [0]);
        assert_eq!(silent(&diff("similarity index 100%\nrename from a\nrename to b\n")), [0, 1, 2]);
        assert!(silent(&diff("old mode 100644\nnew mode 100755\n")).is_empty());
    }

    #[test]
    fn lines_are_found_again_where_they_went() {
        let before = diff("@@ -3,4 +3,4 @@\n }\n-old\n+new\n }\n");
        let lines: Vec<_> = before.lines[2..4].iter().map(Line::trace).collect();
        let after = diff("@@ -1,9 +1,9 @@\n+more\n }\n-old\n+new\n }\n x\n }\n");
        assert_eq!(after.find(&lines, 2), Some(3));
        // A line that occurs more than once is the nearest of them.
        let brace = [before.lines[4].trace()];
        assert_eq!((after.find(&brace, 2), after.find(&brace, 6), after.find(&brace, 99)), (Some(2), Some(5), Some(7)));
        assert_eq!(after.find(&[(false, "old".into())], 2), None, "it went");
        assert_eq!(after.find(&vec![(false, String::new()); 40], 0), None);
    }

    #[test]
    fn a_line_is_followed_from_one_version_to_the_next() {
        let before = diff("@@ -1,7 +1,9 @@\n one {\n+a\n }\n two {\n+b\n }\n three {\n c\n }\n");
        let braces = [3, 6, 9];
        assert!(braces.iter().all(|&at| before.lines[at].text == "}"));
        let at = |after: &Diff| braces.map(|brace| after.moved(&before, brace, brace));
        // Lines came above them all: each is the one it was, not the nearest.
        let above = diff("@@ -1,7 +1,12 @@\n+x\n+y\n+z\n one {\n+a\n }\n two {\n+b\n }\n three {\n c\n }\n");
        assert_eq!(at(&above), [Some(6), Some(9), Some(12)]);
        assert_eq!(above.moved(&before, 4, 6), Some(7), "lines go together");
        // Changes above and below: told by what is around it.
        let both = diff("@@ -1,7 +1,11 @@\n+x\n+y\n+z\n one {\n+a\n }\n two {\n+b\n }\n three {\n+d\n }\n");
        assert_eq!(at(&both), [Some(6), Some(9), Some(12)]);
        // The whole of the second went: its brace is none of the others.
        let less = diff("@@ -1,7 +1,8 @@\n+x\n one {\n+a\n }\n Three {\n c\n+d\n }\n");
        assert_eq!(at(&less), [Some(4), None, Some(8)], "the last line stays the last");
        assert_eq!(less.moved(&before, 5, 5), None, "it went");
        // The only line that reads so is it, wherever it went.
        let away = diff("@@ -1,2 +1,4 @@\n+x\n three {\n+w\n }\n+y\n");
        assert_eq!((away.moved(&before, 7, 7), away.moved(&before, 9, 9)), (Some(2), None));
        assert_eq!(before.moved(&before, 40, 41), None);
    }
}
