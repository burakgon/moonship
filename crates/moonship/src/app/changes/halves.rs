//! Which changes of a file the next commit takes. The page shows the folder
//! against the last commit, and what is staged lies between the two: a
//! file's computer tells both halves, what is staged and what is not. A
//! change of the page is found in them by the lines a half shares with it,
//! the last commit's in the first and the folder's in the second.
use super::{Connection, View};
use crate::app::projects::{read, request};
use crate::review::ship::staging::{MOVED, digest};
use std::sync::mpsc;

/// The most files staged in part that are looked at.
const MOST: usize = 60;

/// Lines of a file, from one on and before another, counted from 1.
type Lines = (usize, usize);

/// A change, from its `@@` line to the next.
#[derive(Debug, PartialEq, Eq)]
struct Change {
    text: String,
    old: Lines,
    new: Lines,
}

/// One side of a range as Git writes it, `-12,4`: one of no lines names the
/// line before it.
fn range(word: &str) -> Option<Lines> {
    let mut numbers = word[1..].split(',').map(|number| number.parse::<usize>().ok());
    let from = numbers.next()??;
    let count = numbers.next().unwrap_or(Some(1))?;
    let from = if count == 0 { from + 1 } else { from };
    Some((from, from + count))
}

impl Change {
    fn read(text: &str) -> Option<Self> {
        let mut words = text.strip_prefix("@@ ")?.split(' ');
        let old = words.next().filter(|word| word.starts_with('-')).and_then(range)?;
        let new = words.next().filter(|word| word.starts_with('+')).and_then(range)?;
        Some(Self { text: text.to_owned(), old, new })
    }

    /// Every change of one file's patch.
    fn all(patch: &str) -> Vec<Self> {
        let mut texts: Vec<String> = Vec::new();
        for line in patch.split_inclusive('\n') {
            if line.starts_with("@@ ") {
                texts.push(line.to_owned());
            } else if let Some(text) = texts.last_mut() {
                text.push_str(line);
            }
        }
        texts.iter().filter_map(|text| Self::read(text)).collect()
    }

    fn side(&self, new: bool) -> Lines {
        if new { self.new } else { self.old }
    }

    /// Its lines on one side, each with its number.
    fn lines(&self, new: bool) -> impl Iterator<Item = (usize, char, &str)> {
        let (mut at, other) = (self.side(new).0, if new { '-' } else { '+' });
        self.text.split_terminator('\n').skip(1).filter_map(move |line| {
            let sign = line.chars().next().unwrap_or(' ');
            if sign == other || sign == '\\' {
                return None;
            }
            at += 1;
            Some((at - 1, sign, line.get(1..).unwrap_or_default()))
        })
    }

    /// Where on a side it changes something: from its first line that
    /// changed to its last. A line only the other side has stands before
    /// the one that follows it.
    fn changed(&self, new: bool) -> Option<Lines> {
        let (mut at, ours) = (self.side(new).0, if new { '+' } else { '-' });
        let mut changed: Option<Lines> = None;
        for line in self.text.split_terminator('\n').skip(1) {
            let touched = match line.chars().next() {
                Some(sign) if sign == ours => (at, at + 1),
                Some('+' | '-') => (at, at),
                Some('\\') => continue,
                _ => {
                    at += 1;
                    continue;
                }
            };
            at = touched.1;
            changed = Some((changed.map_or(touched.0, |(from, _)| from), touched.1));
        }
        changed
    }

    /// Whether it is of the page's change `shown`.
    fn within(&self, shown: &Self, new: bool) -> bool {
        let (from, to) = shown.side(new);
        self.changed(new).is_some_and(|(first, last)| first >= from && last <= to)
    }

    /// Whether the page's change `shown` has its lines as they are. Where
    /// the page hides whitespace, that does not count.
    fn as_shown(&self, shown: &Self, new: bool, loose: bool) -> bool {
        let bare = |text: &str| text.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        let mut seen = shown.lines(new).peekable();
        self.lines(new).all(|(at, _, text)| {
            while seen.next_if(|(number, ..)| *number < at).is_some() {}
            seen.peek().is_none_or(|&(number, _, was)| number != at || was == text || (loose && bare(was) == bare(text)))
        })
    }
}

/// What of a file is staged, and what is not.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Halves {
    staged: Vec<Change>,
    unstaged: Vec<Change>,
}

impl Halves {
    /// From the two patches of a file, as its computer gives them.
    pub fn read(staged: &str, unstaged: &str) -> Self {
        Self { staged: Change::all(staged), unstaged: Change::all(unstaged) }
    }

    /// What a press does with the change of the page whose `@@` line this
    /// is: into the commit while some of it is not there (false), else out
    /// of it again (true). None where neither half has any of it.
    pub fn out(&self, shown: &str) -> Option<bool> {
        let shown = Change::read(shown)?;
        if self.unstaged.iter().any(|change| change.within(&shown, true)) {
            return Some(false);
        }
        self.staged.iter().any(|change| change.within(&shown, false)).then_some(true)
    }
}

/// The two patches of an answer, each with its lines.
fn told(body: &str) -> Option<(String, String)> {
    let root = read(body)?;
    let half = |name| Some(root.get(name)?.as_str()?.to_owned());
    Some((half("staged")?, half("unstaged")?))
}

/// Asks a computer for the halves of a file.
fn ask(connection: &Connection, workspace: &str, path: &str) -> Result<(String, String), String> {
    let body = request(connection, &["halves", workspace, path])?;
    told(&body).ok_or_else(|| MOVED.into())
}

/// Reads the halves of files staged in part, one after the other, each told
/// as it is read.
pub(super) fn start(view: View, connection: Connection, workspace: String, mut paths: Vec<String>) -> Option<mpsc::Receiver<(String, Option<Halves>)>> {
    let (tx, rx) = mpsc::channel();
    let wake = view.waker();
    paths.truncate(MOST);
    let work = move || {
        for path in paths {
            let halves = ask(&connection, &workspace, &path).ok().map(|(staged, unstaged)| Halves::read(&staged, &unstaged));
            if tx.send((path, halves)).is_err() {
                return;
            }
            wake.wake();
        }
    };
    std::thread::Builder::new().name("diff-halves".into()).spawn(work).ok()?;
    Some(rx)
}

/// What of a half makes up the page's change `shown`, each as its computer
/// names it: by its `@@` line and the digest of its lines. The last comes
/// first, so that none that is still to go has moved. `MOVED` where the
/// file is not what was shown any more.
fn parts(half: &str, shown: &str, out: bool, loose: bool) -> Result<Vec<(String, String)>, &'static str> {
    let shown = Change::read(shown).ok_or(MOVED)?;
    let all = Change::all(half);
    let its: Vec<&Change> = all.iter().rev().filter(|change| change.within(&shown, !out)).collect();
    if its.is_empty() || !its.iter().all(|change| change.as_shown(&shown, !out, loose)) {
        return Err(MOVED);
    }
    Ok(its.iter().map(|change| (change.text.lines().next().unwrap_or_default().to_owned(), digest(&change.text))).collect())
}

/// Puts the page's change `shown` of a file into the index, or takes it
/// `out` again. Its computer looks at each part once more before it is
/// applied, and changes nothing where it is another by then.
pub fn index(connection: &Connection, workspace: &str, path: &str, shown: &str, out: bool, loose: bool) -> Result<(), String> {
    let (staged, unstaged) = ask(connection, workspace, path)?;
    for (header, digest) in parts(if out { &staged } else { &unstaged }, shown, out, loose)? {
        request(connection, &[if out { "unstage-hunk" } else { "stage-hunk" }, workspace, path, &header, &digest])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The last commit's 1 to 40 with a line changed, one added and one
    /// taken out, as Git shows it against the folder.
    const PAGE: [&str; 3] = [
        "@@ -2,7 +2,7 @@ 1\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n",
        "@@ -17,6 +17,7 @@ 16\n 17\n 18\n 19\n+new\n 20\n 21\n 22\n",
        "@@ -31,7 +32,6 @@ 30\n 31\n 32\n 33\n-34\n 35\n 36\n 37\n",
    ];

    /// The same with the second change staged alone.
    fn second() -> Halves {
        Halves::read(
            PAGE[1],
            "--- a/n\n+++ b/n\n@@ -2,7 +2,7 @@ 1\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n@@ -32,7 +32,6 @@ 30\n 31\n 32\n 33\n-34\n 35\n 36\n 37\n",
        )
    }

    #[test]
    fn each_change_of_a_file_staged_in_part_goes_in_or_comes_out_by_itself() {
        let halves = second();
        assert_eq!((halves.staged.len(), halves.unstaged.len()), (1, 2));
        assert_eq!(PAGE.map(|shown| halves.out(shown)), [Some(false), Some(true), Some(false)]);
        // The whole file as one change: what is left goes in first.
        assert_eq!(halves.out("@@ -1,40 +1,40 @@\n"), Some(false));
        assert_eq!(Halves { unstaged: Vec::new(), ..second() }.out("@@ -1,40 +1,40 @@\n"), Some(true));
        // One that is in neither half is let be.
        assert_eq!(halves.out("@@ -25,1 +26,1 @@\n-25\n+x\n"), None);
    }

    #[test]
    fn an_answer_holds_whole_patches() {
        let said = told(r#"{"version":1,"staged":"","unstaged":"@@ -1 +1 @@\n-\tone\n+two\n"}"#);
        assert_eq!(said, Some((String::new(), "@@ -1 +1 @@\n-\tone\n+two\n".to_owned())));
        assert_eq!(told(r#"{"version":1,"staged":""}"#), None);
    }

    #[test]
    fn a_change_is_named_as_the_half_it_is_in_has_it_and_never_where_it_is_another_now() {
        let unstaged = "@@ -2,7 +2,7 @@ 1\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n@@ -32,7 +32,6 @@ 30\n 31\n 32\n 33\n-34\n 35\n 36\n 37\n";
        // The third is further down in the index than in the last commit.
        let third = parts(unstaged, PAGE[2], false, false).unwrap();
        assert_eq!(third.iter().map(|(header, _)| header.as_str()).collect::<Vec<_>>(), ["@@ -32,7 +32,6 @@ 30"]);
        assert_eq!(third[0].1, digest("@@ -32,7 +32,6 @@ 30\n 31\n 32\n 33\n-34\n 35\n 36\n 37\n"));
        // Both, the last first.
        let whole: String = std::iter::once("@@ -1,40 +1,40 @@\n".to_owned()).chain((1..=40).map(|n| match n {
            5 => "-5\n+five\n".to_owned(),
            19 => " 19\n+new\n".to_owned(),
            34 => "-34\n".to_owned(),
            n => format!(" {n}\n"),
        })).collect();
        let both = parts(unstaged, &whole, false, false).unwrap();
        assert_eq!(both.iter().map(|(header, _)| header.split(' ').nth(1).unwrap()).collect::<Vec<_>>(), ["-32,7", "-2,7"]);
        // The folder's line is another now: what was shown is not what
        // would go in.
        assert_eq!(parts(&unstaged.replace("+five", "+six"), PAGE[0], false, false), Err(MOVED));
        assert_eq!(parts(unstaged, PAGE[1], false, false), Err(MOVED), "it is staged already");
        // Whitespace counts, but where the page hides it.
        let spaced = unstaged.replace("+five", "+  five");
        assert_eq!(parts(&spaced, PAGE[0], false, false), Err(MOVED));
        assert_eq!(parts(&spaced, PAGE[0], false, true).map(|parts| parts.len()), Ok(1));
        // Out again: by the last commit's lines.
        assert_eq!(parts(PAGE[1], PAGE[1], true, false).unwrap()[0].0, "@@ -17,6 +17,7 @@ 16");
    }

    #[test]
    fn the_ends_of_a_file_and_one_with_no_lines_have_their_place() {
        // Lines before the first, after the last, and of a file that was
        // empty: their ranges name the line before.
        assert_eq!(range("-0,0"), Some((1, 1)));
        assert_eq!(range("+7"), Some((7, 8)));
        let first = Change::read("@@ -1,3 +1,4 @@\n+zero\n 1\n 2\n 3\n").unwrap();
        assert_eq!((first.changed(true), first.changed(false)), (Some((1, 2)), Some((1, 1))));
        let last = Change::read("@@ -38,3 +38,4 @@ 37\n 38\n 39\n 40\n+end\n\\ No newline at end of file\n").unwrap();
        assert_eq!((last.changed(true), last.changed(false)), (Some((41, 42)), Some((41, 41))));
        let gone = Change::read("@@ -1,2 +0,0 @@\n-1\n-2\n").unwrap();
        assert_eq!((gone.changed(true), gone.changed(false)), (Some((1, 1)), Some((1, 3))));
        for change in [first, last, gone] {
            assert!(change.within(&change, true) && change.within(&change, false), "{change:?}");
            assert!(change.as_shown(&change, true, false) && change.as_shown(&change, false, false), "{change:?}");
        }
    }
}
