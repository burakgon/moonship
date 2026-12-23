//! A unified diff of two texts, line by line: what an edit to approve
//! looks like before it is made, in the shape of a finished step's diff.

/// Lines kept around a change.
const AROUND: usize = 3;

/// Past this many pairs of lines to compare, the middle is told as taken
/// and added whole, so that a huge rewrite never costs much.
const COMPARED: usize = 4 << 20;

/// `old` becoming `new` as a unified diff of `path` (`a/` and `b/` before a
/// path in the folder): hunks with three lines around each change and the
/// lines' numbers. A new file is all its lines; nothing changed, nothing.
pub fn unified(path: &str, old: Option<&str>, new: &str) -> String {
    unified_after(0, path, old, new)
}

/// The same for a piece of a file, which begins after `before` lines of it.
pub fn unified_after(before: usize, path: &str, old: Option<&str>, new: &str) -> String {
    let (from, to) = if path.starts_with(['/', '~']) { (path.to_owned(), path.to_owned()) } else { (format!("a/{path}"), format!("b/{path}")) };
    let Some(old) = old else {
        let lines: Vec<&str> = new.lines().collect();
        let mut diff = format!("--- /dev/null\n+++ {to}\n@@ -0,0 +1,{} @@\n", lines.len());
        for line in lines {
            diff += &format!("+{line}\n");
        }
        return diff;
    };
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let ops = compare(&a, &b);
    if ops.iter().all(|op| matches!(op, Op::Same)) {
        return String::new();
    }
    let mut diff = format!("--- {from}\n+++ {to}\n");
    // Where each operation stands in the old and the new text.
    let mut places = Vec::with_capacity(ops.len());
    let (mut i, mut j) = (0, 0);
    for op in &ops {
        places.push((i, j));
        match op {
            Op::Same => (i, j) = (i + 1, j + 1),
            Op::Taken => i += 1,
            Op::Added => j += 1,
        }
    }
    let changed: Vec<usize> = ops.iter().enumerate().filter(|(_, op)| !matches!(op, Op::Same)).map(|(k, _)| k).collect();
    let mut at = 0;
    while at < changed.len() {
        // A hunk runs from three lines before its first change to three
        // after its last, taking in changes that close.
        let first = changed[at];
        let mut last = first;
        while at + 1 < changed.len() && changed[at + 1] <= last + 2 * AROUND + 1 {
            at += 1;
            last = changed[at];
        }
        at += 1;
        let start = first.saturating_sub(AROUND);
        let end = (last + AROUND + 1).min(ops.len());
        let (old_from, new_from) = places[start];
        let old_count = ops[start..end].iter().filter(|op| !matches!(op, Op::Added)).count();
        let new_count = ops[start..end].iter().filter(|op| !matches!(op, Op::Taken)).count();
        let number = |from: usize, count: usize| before + if count == 0 { from } else { from + 1 };
        diff += &format!("@@ -{},{old_count} +{},{new_count} @@\n", number(old_from, old_count), number(new_from, new_count));
        for k in start..end {
            let (i, j) = places[k];
            match ops[k] {
                Op::Same => diff += &format!(" {}\n", a[i]),
                Op::Taken => diff += &format!("-{}\n", a[i]),
                Op::Added => diff += &format!("+{}\n", b[j]),
            }
        }
    }
    diff
}

/// What a line of a unified diff is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Line<'a> {
    /// The lines that follow are this file's; whether the change deletes it.
    File(&'a str, bool),
    /// Where the lines that follow stand, or what is said of the one before.
    Place(&'a str),
    /// A line of the file: kept (a space), taken away or added, by its sign;
    /// its number, before the change if it is taken away; its text.
    Of(char, u64, &'a str),
}

/// Reads a unified diff. A hunk says how many lines it has, and all of them
/// are lines of the file: `++i;` added and `-- so` taken away look like the
/// two lines that name one. After a hunk that does not say it, as in an edit
/// that was refused, only `diff --git` begins another file.
pub fn read(diff: &str) -> impl Iterator<Item = Line<'_>> {
    let mut lines = diff.lines().peekable();
    // The next line's numbers, how many lines its hunk has left, both before
    // and after the change, and whether it said so.
    let (mut old, mut new, mut olds, mut news, mut counted) = (1u64, 1u64, 0u64, 0u64, true);
    std::iter::from_fn(move || {
        loop {
            let line = lines.next()?;
            if olds == 0 && news == 0 {
                if line.starts_with("diff --git ") {
                    counted = true;
                    continue;
                }
                if counted && line.starts_with("index ") {
                    continue;
                }
                if let Some(from) = line.strip_prefix("--- ").filter(|_| counted)
                    && let Some(to) = lines.next_if(|next| next.starts_with("+++ "))
                {
                    let to = &to[4..];
                    let gone = to == "/dev/null";
                    return Some(Line::File(if gone { from.strip_prefix("a/").unwrap_or(from) } else { to.strip_prefix("b/").unwrap_or(to) }, gone));
                }
                if line.starts_with("@@") {
                    let places = places(line);
                    counted = places.is_some();
                    (old, olds, new, news) = places.unwrap_or((1, 0, 1, 0));
                    return Some(Line::Place(line));
                }
            }
            let (before, after) = (old, new);
            let sign = line.chars().next().unwrap_or(' ');
            if sign == '\\' {
                return Some(Line::Place(line));
            }
            if sign != '+' {
                (old, olds) = (old.saturating_add(1), olds.saturating_sub(1));
            }
            if sign != '-' {
                (new, news) = (new.saturating_add(1), news.saturating_sub(1));
            }
            return Some(match sign {
                '-' => Line::Of('-', before, &line[1..]),
                '+' => Line::Of('+', after, &line[1..]),
                _ => Line::Of(' ', after, line.strip_prefix(' ').unwrap_or(line)),
            });
        }
    })
}

/// Where a hunk begins and how many lines it has, before the change and
/// after it: `@@ -a,b +c,d @@`.
fn places(line: &str) -> Option<(u64, u64, u64, u64)> {
    let mut parts = line.strip_prefix("@@ ")?.split(' ');
    let place = |part: Option<&str>, sign: char| {
        let part = part?.strip_prefix(sign)?;
        let (from, count) = part.split_once(',').unwrap_or((part, "1"));
        Some((from.parse().ok()?, count.parse().ok()?))
    };
    let ((old, olds), (new, news)) = (place(parts.next(), '-')?, place(parts.next(), '+')?);
    (parts.next() == Some("@@")).then_some((old, olds, new, news))
}

/// How many lines a unified diff adds, and how many it takes away.
pub fn counts(diff: &str) -> (u64, u64) {
    let of = |sign: char| read(diff).filter(|line| matches!(line, Line::Of(one, ..) if *one == sign)).count() as u64;
    (of('+'), of('-'))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Same,
    Taken,
    Added,
}

/// The lines of `a` and `b` as kept, taken and added: the longest run
/// they share is kept, the ends they share first of all.
fn compare(a: &[&str], b: &[&str]) -> Vec<Op> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut ops = vec![Op::Same; head];
    if x.len().saturating_mul(y.len()) > COMPARED {
        ops.extend(std::iter::repeat_n(Op::Taken, x.len()));
        ops.extend(std::iter::repeat_n(Op::Added, y.len()));
    } else {
        // The length of the longest common run from each pair of places.
        let width = y.len() + 1;
        let mut longest = vec![0u32; (x.len() + 1) * width];
        for i in (0..x.len()).rev() {
            for j in (0..y.len()).rev() {
                longest[i * width + j] = if x[i] == y[j] { longest[(i + 1) * width + j + 1] + 1 } else { longest[(i + 1) * width + j].max(longest[i * width + j + 1]) };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < x.len() || j < y.len() {
            if i < x.len() && j < y.len() && x[i] == y[j] {
                ops.push(Op::Same);
                (i, j) = (i + 1, j + 1);
            } else if j == y.len() || (i < x.len() && longest[(i + 1) * width + j] >= longest[i * width + j + 1]) {
                // What goes comes before what comes, as in a diff.
                ops.push(Op::Taken);
                i += 1;
            } else {
                ops.push(Op::Added);
                j += 1;
            }
        }
    }
    ops.extend(std::iter::repeat_n(Op::Same, tail));
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_is_told_by_the_lines_it_changes_with_three_around_and_their_numbers() {
        let old = "a\nb\nc\nd\ne\nf\ng\nh\ni\n";
        let new = "a\nb\nc\nd\nE\nf\ng\nh\ni\n";
        assert_eq!(unified("x.py", Some(old), new), "--- a/x.py\n+++ b/x.py\n@@ -2,7 +2,7 @@\n b\n c\n d\n-e\n+E\n f\n g\n h\n");
        // A line kept between two changed is kept, not taken and added.
        let old = "def f():\n    return 1\n";
        let new = "def f():\n    x = 2\n    return 1\n";
        assert_eq!(unified("m.py", Some(old), new), "--- a/m.py\n+++ b/m.py\n@@ -1,2 +1,3 @@\n def f():\n+    x = 2\n     return 1\n");
        // Two changes far apart are two hunks.
        let old: String = (1..=20).map(|n| format!("{n}\n")).collect();
        let new: String = (1..=20).map(|n| match n { 2 => "two\n".to_owned(), 18 => "eighteen\n".to_owned(), n => format!("{n}\n") }).collect();
        let diff = unified("n", Some(&old), &new);
        assert_eq!(diff.matches("@@ -").count(), 2, "{diff}");
        assert!(diff.contains("@@ -1,5 +1,5 @@\n 1\n-2\n+two\n 3\n 4\n 5\n") && diff.contains("@@ -15,6 +15,6 @@\n 15\n 16\n 17\n-18\n+eighteen\n 19\n 20\n"), "{diff}");
        // A new file is all its lines; nothing changed is nothing.
        assert_eq!(unified("new.rs", None, "one\ntwo\n"), "--- /dev/null\n+++ b/new.rs\n@@ -0,0 +1,2 @@\n+one\n+two\n");
        assert_eq!(unified("same", Some("x\n"), "x\n"), "");
    }

    /// The lines of a diff as they are read: a file's name by its own sign.
    fn told(diff: &str) -> Vec<String> {
        read(diff)
            .map(|line| match line {
                Line::File(name, gone) => format!("{} {name}", if gone { "gone" } else { "file" }),
                Line::Place(said) => said.to_owned(),
                Line::Of(sign, number, text) => format!("{number}{sign}{text}"),
            })
            .collect()
    }

    #[test]
    fn a_line_that_looks_like_a_file_s_name_is_a_line_of_the_file() {
        let sql = unified("q.sql", Some("a\n-- DROP TABLE x;\nb\n"), "a\n++i;\nb\n");
        assert_eq!(told(&sql), ["file q.sql", "@@ -1,3 +1,3 @@", "1 a", "2--- DROP TABLE x;", "2+++i;", "3 b"]);
        assert_eq!(counts(&sql), (1, 1));
        // The rule of a YAML file, taken away and added, beside each other.
        let yaml = unified("a.yml", Some("---\nkey: 1\n"), "key: 1\n---\n");
        assert_eq!(told(&yaml), ["file a.yml", "@@ -1,2 +1,2 @@", "1----", "1 key: 1", "2+---"]);
        assert_eq!(counts(&unified("n", None, "+++ b/x\n--- a/x\n")), (2, 0));
        assert_eq!(told(&unified("n", None, "+++ b/x\n")), ["file n", "@@ -0,0 +1,1 @@", "1++++ b/x"]);
        // Several changes stand one after another with nothing between; the
        // lines of the one are not the name of the next.
        let two = unified("a.sql", Some("-- one\n"), "++ two\n") + &unified("~/.zshrc", None, "x\n") + "--- a/gone\n+++ /dev/null\n@@ -1 +0,0 @@\n-- a\n";
        assert_eq!(told(&two), ["file a.sql", "@@ -1,1 +1,1 @@", "1--- one", "1+++ two", "file ~/.zshrc", "@@ -0,0 +1,1 @@", "1+x", "gone gone", "@@ -1 +0,0 @@", "1-- a"]);
        assert_eq!(counts(&two), (2, 2));
    }

    #[test]
    fn a_hunk_that_does_not_say_how_long_it_is_has_all_lines_until_git_names_another_file() {
        let refused = "--- a/x\n+++ b/x\n@@ ## 🚀 Kurulum\n-eski\n--- a/y\n+++ b/y\n@@ çiz() Özet\n satır\ndiff --git a/z b/z\nindex 1..2\n--- a/z\n+++ b/z\n@@ -4 +4 @@\n-old\n\\ No newline at end of file\n+new";
        assert_eq!(told(refused), ["file x", "@@ ## 🚀 Kurulum", "1-eski", "2--- a/y", "1+++ b/y", "@@ çiz() Özet", "1 satır", "file z", "@@ -4 +4 @@", "4-old", "\\ No newline at end of file", "4+new"]);
        // What is no line of a diff loses no letter.
        assert_eq!(told("plain\n\n@@ -1,2 +x @@"), ["1 plain", "2 ", "@@ -1,2 +x @@"]);
    }
}
