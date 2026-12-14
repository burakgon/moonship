//! A display row keeps the original patch line. Wrapping does not
//! change what a user selects, copies or adds to the composer.
use crate::review::Patch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Hunk,
    Add,
    Remove,
    Context,
    Info,
}

#[derive(Debug)]
pub(super) struct Line {
    pub kind: Kind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
}

#[derive(Debug)]
pub(super) struct Diff {
    pub patch: Patch,
    pub lines: Vec<Line>,
    pub plus: usize,
    pub minus: usize,
    pub hunks: Vec<usize>,
}

pub(super) fn visible(s: &str) -> String {
    let mut text = String::new();
    for ch in s.chars() {
        match ch {
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("    "),
            '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{061c}' => text.extend(ch.escape_unicode()),
            c if c.is_control() => text.extend(c.escape_default()),
            _ => text.push(ch),
        }
    }
    text
}

fn start(range: &str, prefix: char) -> Option<u32> {
    range.strip_prefix(prefix)?.split(',').next()?.parse().ok()
}

impl Diff {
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

    pub fn excerpt(&self, at: usize, whole: bool) -> Result<String, &'static str> {
        let file = &self.patch.file;
        let chosen = &self.lines[at];
        let number = chosen.new.or(chosen.old);
        let hunk = self.hunks.partition_point(|&i| i <= at);
        let end = self.hunks.get(hunk).copied().unwrap_or(self.lines.len());
        let region = if whole {
            self.hunks.get(hunk.wrapping_sub(1)).copied().unwrap_or(0)..end
        } else {
            at..at + 1
        };
        let side = if file.staged { "Staged" } else { "Unstaged" };
        let location = if whole {
            String::new()
        } else {
            number
                .map(|n| format!("#{n}{}", if chosen.new.is_none() { " (old)" } else { "" }))
                .unwrap_or_default()
        };
        let mut text = format!("{side} · {}{location}\n", visible(&file.path));
        for line in &self.lines[region] {
            let mark = match line.kind {
                Kind::Add => "+",
                Kind::Remove => "-",
                Kind::Context => " ",
                _ => "",
            };
            text.push_str(&format!("> {mark}{}\n", line.text));
            if text.len() > crate::consult::QUESTION - 1024 {
                return Err("Select a shorter change or a single line.");
            }
        }
        Ok(text)
    }
}

#[derive(Debug)]
pub(super) struct Row {
    pub line: usize,
    pub from: usize,
    pub to: usize,
}

pub(super) fn wrap(lines: &[Line], width: usize) -> Vec<Row> {
    let width = width.max(2);
    let mut rows = Vec::with_capacity(lines.len());
    for (line, part) in lines.iter().enumerate() {
        let (mut start, mut n, mut cells) = (0, 0, 0);
        for segment in vt::graphemes(&part.text) {
            let w = vt::cluster_width(segment).max(1);
            if cells + w > width {
                rows.push(Row {
                    line,
                    from: start,
                    to: n,
                });
                start = n;
                cells = 0;
            }
            cells += w;
            n += segment.len();
        }
        rows.push(Row {
            line,
            from: start,
            to: n,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_wrap_preserves_whole_lines_and_hunks_keep_both_line_numbers() {
        let patch=Patch{
            file:crate::review::File{path:"src/app.rs".into(),from:None,status:'M',staged:false},digest:[0;32],
            text:"diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -3,2 +3,2 @@\n-previous\n+new 你好 ✏️\n one\n@@ -17 +18 @@\n-old\n+next\n".into()
        };
        let diff = Diff::read(patch).unwrap();
        assert_eq!(diff.hunks, [0, 4]);
        assert_eq!((diff.plus, diff.minus), (2, 2));
        assert_eq!(diff.lines[1].old, Some(3));
        assert_eq!(diff.lines[3].new, Some(4));
        assert_eq!(diff.lines[6].new, Some(18));
        let rows = wrap(&diff.lines, 5);
        let combined = rows
            .iter()
            .filter(|r| r.line == 2)
            .map(|r| &diff.lines[2].text[r.from..r.to])
            .collect::<String>();
        assert_eq!(combined, "new 你好 ✏️");
        assert!(diff.excerpt(1, false).unwrap().contains("#3 (old)"));
        assert!(!diff.excerpt(2, true).unwrap().contains("next"));
        assert!(diff.excerpt(2, false).unwrap().contains("+new 你好 ✏️"));
        assert!(!visible("x\u{202e}\n").contains('\u{202e}'));
    }
}
