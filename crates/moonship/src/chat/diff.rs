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
}
