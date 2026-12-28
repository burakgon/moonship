//! What changed in a file since its last commit, beside its lines: a bar in
//! the margin for lines added or changed, a mark between lines for lines
//! taken away. A press on one shows what was there, with Revert; Next
//! Change and Previous Change go from one to the next. And who last
//! changed a line, on demand. The file as committed and who wrote a line
//! come from the file's computer (`Act::Base`, `Act::Blame`); the lines are
//! compared here, as they are typed.
use super::{
    Action, Files,
    layout::{Bounds, Canvas, rect, right},
};
use crate::app::{card, card::tint, glyphs::Style, icons::Icon, renderer::{Align, Mark}};
use crate::review::files::{self, Act, Answer, Blame};
use desktop::window::View;
use std::{
    hash::{Hash, Hasher},
    sync::mpsc,
    time::{Duration, Instant},
};

/// How different two versions may be before they are compared no
/// further: past it, all between what they share at the start and at the
/// end is one change.
const MOST_EDITS: usize = 1000;
/// How often the file as committed is asked for again, for a commit made
/// meanwhile.
const AGAIN: Duration = Duration::from_secs(15);
/// The most lines of before a change's card shows.
const SHOWN: usize = 12;

/// A run of lines that differs from the last commit: from `start` (from 0)
/// `count` lines of the file now, where `old` were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Hunk {
    pub start: usize,
    pub count: usize,
    pub old: Vec<String>,
}

impl Hunk {
    fn kind(&self) -> Kind {
        match (self.count, self.old.is_empty()) {
            (0, _) => Kind::Removed,
            (_, true) => Kind::Added,
            _ => Kind::Changed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Added,
    Changed,
    Removed,
}

/// The pairs of lines `a` and `b` share, in order, by the fewest edits
/// (Myers, 1986); none past `most` edits.
fn shared(a: &[&str], b: &[&str], most: usize) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let most = most.min(a.len() + b.len()) as isize;
    let off = most + 1;
    let mut v = vec![0isize; (2 * most + 3) as usize];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=most {
        trace.push(v[(off - d) as usize..=(off + d) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let at = |k: isize| v[(off + k) as usize];
            let mut x = if k == -d || (k != d && at(k - 1) < at(k + 1)) { at(k + 1) } else { at(k - 1) + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[(off + k) as usize] = x;
            if x >= n && y >= m {
                // Back from the end, edit by edit, keeping what is shared.
                let (mut x, mut y) = (n, m);
                let mut pairs = Vec::new();
                for d in (1..=d).rev() {
                    let before = &trace[d as usize];
                    let at = |k: isize| before[(k + d) as usize];
                    let k = x - y;
                    let prev = if k == -d || (k != d && at(k - 1) < at(k + 1)) { k + 1 } else { k - 1 };
                    let px = at(prev);
                    let py = px - prev;
                    while x > px && y > py {
                        pairs.push(((x - 1) as usize, (y - 1) as usize));
                        x -= 1;
                        y -= 1;
                    }
                    (x, y) = (px, py);
                }
                while x > 0 && y > 0 {
                    pairs.push(((x - 1) as usize, (y - 1) as usize));
                    x -= 1;
                    y -= 1;
                }
                pairs.reverse();
                return Some(pairs);
            }
        }
    }
    None
}

/// What differs in `new` from `old`, line by line.
pub(super) fn hunks(old: &str, new: &str) -> Vec<Hunk> {
    let mut a: Vec<&str> = old.split('\n').collect();
    let mut b: Vec<&str> = new.split('\n').collect();
    // What follows the last line break of both is no line.
    if a.last() == Some(&"") && b.last() == Some(&"") {
        a.pop();
        b.pop();
    }
    let first = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let last = a[first..].iter().rev().zip(b[first..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (a_mid, b_mid) = (&a[first..a.len() - last], &b[first..b.len() - last]);
    let pairs = shared(a_mid, b_mid, MOST_EDITS).unwrap_or_default();
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (pi, pj) in pairs.into_iter().chain([(a_mid.len(), b_mid.len())]) {
        if pi > i || pj > j {
            out.push(Hunk { start: first + j, count: pj - j, old: a_mid[i..pi].iter().map(|s| (*s).to_owned()).collect() });
        }
        (i, j) = (pi + 1, pj + 1);
    }
    out
}

/// How long ago a time was, in words.
fn ago(then: u64, now: u64) -> String {
    let s = now.saturating_sub(then);
    let (n, unit) = match s {
        ..60 => return "just now".into(),
        60..3600 => (s / 60, "minute"),
        3600..86_400 => (s / 3600, "hour"),
        86_400..2_592_000 => (s / 86_400, "day"),
        2_592_000..31_536_000 => (s / 2_592_000, "month"),
        _ => (s / 31_536_000, "year"),
    };
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// Who last changed a line, asked of the file's computer.
struct Blamed {
    line: usize,
    reply: Option<mpsc::Receiver<files::Result<Answer>>>,
    said: Option<files::Result<Blame>>,
}

#[derive(Default)]
pub(super) struct Margin {
    path: String,
    /// The file as committed last: None until known; Some(None) if it has
    /// no commit, or no Git.
    base: Option<Option<String>>,
    asked: Option<Instant>,
    asking: Option<mpsc::Receiver<files::Result<Answer>>>,
    pub hunks: Vec<Hunk>,
    /// What the hunks are of.
    of: u64,
    /// The change whose card is open.
    pub open: Option<usize>,
    blamed: Option<Blamed>,
}

impl Margin {
    pub(super) fn shows(&self) -> bool {
        self.open.is_some() || self.blamed.is_some()
    }
    pub(super) fn close(&mut self) {
        self.open = None;
        self.blamed = None;
    }
}

fn hash(text: &str) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl Files {
    fn ask_git(&self, view: View, act: Act) -> Option<mpsc::Receiver<files::Result<Answer>>> {
        let c = self.catalog.as_ref().filter(|c| c.whole)?;
        let (tx, rx) = mpsc::channel();
        let (conn, call) = (self.connection.clone(), self.call.clone().act(c.project, act));
        let waker = view.waker();
        std::thread::Builder::new()
            .name("file-margin".into())
            .spawn(move || {
                let answer = if conn.retired() || conn.stale() {
                    Err(files::Issue::Offline)
                } else {
                    conn.stream(false).map_err(|_| files::Issue::Offline).and_then(|stream| files::run(stream, conn.remote(), call))
                };
                if tx.send(answer).is_ok() {
                    waker.wake();
                }
            })
            .ok()?;
        Some(rx)
    }

    /// Keeps what changed since the last commit in step with the text.
    pub(super) fn tend_margin(&mut self, view: View, key: bool) {
        let Some(e) = &self.editor else {
            self.margin = Margin::default();
            return;
        };
        if self.margin.path != e.doc.path {
            self.margin = Margin { path: e.doc.path.clone(), ..Margin::default() };
        }
        if let Some(reply) = &self.margin.asking {
            match reply.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                answer => {
                    self.margin.asking = None;
                    if let Ok(Ok(Answer::Base(base))) = answer {
                        self.margin.base = Some(base);
                        self.margin.of = 0;
                    }
                    view.request_frame();
                }
            }
        }
        if let Some(b) = &mut self.margin.blamed
            && let Some(reply) = &b.reply
        {
            match reply.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                answer => {
                    b.reply = None;
                    b.said = Some(match answer {
                        Ok(Ok(Answer::Blame(blame))) => Ok(blame),
                        Ok(Err(issue)) => Err(issue),
                        _ => Err(files::Issue::Offline),
                    });
                    view.request_frame();
                }
            }
        }
        if key && self.margin.asking.is_none() && self.margin.asked.is_none_or(|at| at.elapsed() >= AGAIN) {
            self.margin.asked = Some(Instant::now());
            let path = self.margin.path.clone();
            self.margin.asking = self.ask_git(view, Act::Base { path });
        }
        self.refresh_hunks();
    }

    /// The changes again, if the text changed since they were found.
    pub(super) fn refresh_hunks(&mut self) {
        let Some(e) = &self.editor else { return };
        let of = hash(&e.field.value);
        if of != self.margin.of {
            self.margin.of = of;
            self.margin.hunks = match &self.margin.base {
                Some(Some(base)) => hunks(base, &e.field.value),
                _ => Vec::new(),
            };
            if self.margin.open.is_some_and(|i| i >= self.margin.hunks.len()) {
                self.margin.open = None;
            }
        }
    }

    /// Edit ▸ Who Changed This Line: of the line of the cursor.
    pub(super) fn blame(&mut self, view: View) {
        let Some(e) = &self.editor else { return };
        let line = e.line(e.field.cursor);
        let text = e.dirty().then(|| e.field.value.clone());
        let act = Act::Blame { path: e.doc.path.clone(), line: line as u32 + 1, text };
        self.margin.open = None;
        let reply = self.ask_git(view, act);
        let failed = reply.is_none().then_some(Err(files::Issue::Update));
        self.margin.blamed = Some(Blamed { line, reply, said: failed });
    }

    /// Goes to the next change, or the one before, and shows it.
    pub(super) fn step_change(&mut self, back: bool) {
        let Some(e) = &mut self.editor else { return };
        let hunks = &self.margin.hunks;
        if hunks.is_empty() {
            self.say(if self.margin.base.as_ref().is_some_and(Option::is_some) { "No changes since the last commit" } else { "Not committed with Git" });
            return;
        }
        let line = e.line(e.field.cursor);
        let i = if back {
            hunks.iter().rposition(|h| h.start < line).unwrap_or(hunks.len() - 1)
        } else {
            hunks.iter().position(|h| h.start > line).unwrap_or(0)
        };
        let start = hunks[i].start;
        e.goto(start + 1);
        self.margin.blamed = None;
        self.margin.open = Some(i);
    }

    /// The lines of the change shown as they were committed, in its place:
    /// one step that one Undo takes back.
    pub(super) fn revert(&mut self) {
        let Some(i) = self.margin.open.take() else { return };
        let (Some(h), Some(e)) = (self.margin.hunks.get(i).cloned(), &mut self.editor) else { return };
        let text = &e.field.value;
        let start = e.lines.get(h.start).copied().unwrap_or(text.len());
        let mut old: String = h.old.iter().map(|l| format!("{l}\n")).collect();
        let (from, to) = if h.count == 0 {
            (start, start)
        } else {
            let end = e.lines.get(h.start + h.count).copied().unwrap_or(text.len());
            (start, end)
        };
        // At the end of a file with no line break after its last line.
        if to == text.len() && !text.ends_with('\n') && !h.old.is_empty() && h.count > 0 {
            old.pop();
        }
        if h.count == 0 && start == text.len() && !text.is_empty() && !text.ends_with('\n') {
            old = format!("\n{}", old.trim_end_matches('\n'));
        }
        e.field.anchor = from;
        e.field.cursor = to;
        if let Err(said) = e.replace(&old) {
            self.say(said);
        }
    }

    /// The bars and marks of what changed, beside the lines in view.
    pub(super) fn draw_margin(&self, c: &mut Canvas, b: Bounds) {
        let Some(e) = &self.editor else { return };
        if self.margin.hunks.is_empty() {
            return;
        }
        let ch = &c.theme.chrome;
        let x = b.code.x - c.px(if b.narrow { 4. } else { 8. });
        let w = c.px(3.).max(2);
        let first = e.at_shown(e.top.max(0.) as usize).0;
        let last = e.at_shown(e.top.max(0.) as usize + b.page().ceil() as usize + 1).0;
        let at = |row: usize| b.row(e.shown(row), e.top).y;
        c.p.marks.push(Mark::Clip(Some(b.body)));
        for (i, h) in self.margin.hunks.iter().enumerate() {
            let color = match h.kind() {
                Kind::Added => ch.status[3],
                Kind::Changed => ch.status[2],
                Kind::Removed => ch.status[4],
            };
            let open = self.margin.open == Some(i);
            let alpha = if open { 0xff } else { 0xd0 };
            if h.kind() == Kind::Removed {
                let row = e.rows.partition_point(|r| r.line < h.start);
                if (first..=last).contains(&row) {
                    let y = at(row);
                    c.p.fill(rect(x - c.px(2.), y - c.px(3.), w + c.px(4.), c.px(6.)), 3., tint(color, alpha));
                }
                continue;
            }
            let top = e.rows.partition_point(|r| r.line < h.start);
            let end = e.rows.partition_point(|r| r.line < h.start + h.count);
            if end <= first || top > last {
                continue;
            }
            // Over the rows of the file alone, not the cards under them.
            let (y0, y1) = (at(top.max(first)), at(end.min(last + 1) - 1) + b.step);
            c.p.fill(rect(x, y0, w, y1 - y0), 1., tint(color, alpha));
        }
        c.p.marks.push(Mark::Clip(None));
    }

    /// The change in the margin under the pointer, by its row.
    pub(super) fn change_at(&self, b: Bounds, x: f64, y: f64) -> Option<usize> {
        let e = self.editor.as_ref()?;
        let strip = f64::from(b.code.x) - f64::from(px(b, 13.));
        if x < strip || x >= f64::from(b.code.x) || !b.body.contains(x, y) {
            return None;
        }
        let shown = (e.top + (y - f64::from(b.body.y)) / f64::from(b.step.max(1))).floor().max(0.) as usize;
        let (row, card) = e.at_shown(shown);
        if card {
            return None;
        }
        let line = e.rows.get(row)?.line;
        self.margin.hunks.iter().position(|h| match h.kind() {
            Kind::Removed => h.start == line || h.start == line + 1,
            _ => (h.start..h.start + h.count).contains(&line),
        })
    }

    /// The card of a change, or of who last changed a line, under it.
    pub(super) fn draw_margin_card(&self, c: &mut Canvas, b: Bounds) {
        let Some(e) = &self.editor else { return };
        let p = |n| px(b, n);
        let ch = &c.theme.chrome;
        let (below, title, lines, revert): (usize, String, Vec<(String, bool)>, bool) = if let Some(i) = self.margin.open
            && let Some(h) = self.margin.hunks.get(i)
        {
            let title = match h.kind() {
                Kind::Added => format!("{} added since the last commit", plural(h.count, "line")),
                Kind::Changed => format!("{} changed since the last commit. Before:", plural(h.count, "line")),
                Kind::Removed => format!("{} taken away since the last commit:", plural(h.old.len(), "line")),
            };
            let mut lines: Vec<(String, bool)> = h.old.iter().take(SHOWN).map(|l| (l.clone(), true)).collect();
            if h.old.len() > SHOWN {
                lines.push((format!("and {} more", plural(h.old.len() - SHOWN, "line")), false));
            }
            (h.start + h.count.max(1) - 1, title, lines, true)
        } else if let Some(blamed) = &self.margin.blamed {
            let (title, lines) = match &blamed.said {
                None => ("Asking Git…".to_owned(), vec![]),
                Some(Ok(blame)) if blame.commit.is_empty() => ("Not committed yet".to_owned(), vec![("This line is yours since the last commit.".to_owned(), false)]),
                Some(Ok(blame)) => {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    let short: String = blame.commit.chars().take(8).collect();
                    (format!("{}, {}", blame.author, ago(blame.time, now)), vec![(blame.summary.clone(), false), (format!("Commit {short}"), false)])
                }
                Some(Err(files::Issue::NotGit)) => ("Not committed with Git".to_owned(), vec![]),
                Some(Err(files::Issue::Update)) => ("That computer can say this once it has Moonship 0.29.".to_owned(), vec![]),
                Some(Err(issue)) => (issue.message().to_owned(), vec![]),
            };
            (blamed.line, title, lines, false)
        } else {
            return;
        };
        let row = e.rows.partition_point(|r| r.line <= below).max(1) - 1;
        let step = b.step;
        let height = p(40.) + step * lines.len() as i32 + if lines.is_empty() { 0 } else { p(6.) };
        let width = (b.code.width + (b.code.x - b.body.x) - p(24.)).min(p(620.));
        let under = b.row(e.shown(row), e.top).y + step + p(4.);
        let y = if under + height <= b.body.y + b.body.height { under } else { (b.row(e.shown(row), e.top).y - height - p(4.)).max(b.body.y) };
        let r = rect(b.code.x - p(8.), y, width, height);
        card::small(r, 10., b.scale, c.theme, c.p.marks);
        // Before its buttons, which are found first.
        c.hit(Action::Card, r);
        let close = rect(right(r) - p(34.), r.y + p(6.), p(28.), p(28.));
        c.icon(Action::CloseCard, close, Icon::Close, 14.);
        let mut end = close.x - p(6.);
        if revert && e.doc.editable && !self.glance {
            let width = (Style::Message.wide("Revert") * b.scale).ceil() as i32 + p(20.);
            let button = rect(end - width, r.y + p(8.), width, p(24.));
            c.button(Action::Revert, button, "Revert", Style::Message, ch.label);
            end = button.x - p(6.);
        }
        c.p.text(rect(r.x + p(14.), r.y, end - r.x - p(20.), p(40.)), &title, Style::Message, Align::Start, ch.label);
        let deleted = c.theme.chrome.status[4];
        for (k, (text, old)) in lines.iter().enumerate() {
            let line = rect(r.x + p(6.), r.y + p(38.) + step * k as i32, r.width - p(12.), step);
            if *old {
                c.p.fill(line, 4., tint(deleted, 0x1c));
                c.p.text(rect(line.x + p(8.), line.y, line.width - p(16.), line.height), &text.replace('\t', "    "), Style::Diff, Align::Start, ch.label);
            } else {
                c.p.text(rect(line.x + p(8.), line.y, line.width - p(16.), line.height), text, Style::Message, Align::Start, ch.secondary);
            }
        }
    }

    /// What the margin says, for the window's description.
    pub(super) fn describe_margin(&self, out: &mut String) {
        use std::fmt::Write;
        for h in &self.margin.hunks {
            let kind = match h.kind() {
                Kind::Added => "added",
                Kind::Changed => "changed",
                Kind::Removed => "removed",
            };
            let _ = writeln!(out, "file-change {kind} {} {} {}", h.start + 1, h.count, h.old.len());
        }
        if let Some(i) = self.margin.open {
            let _ = writeln!(out, "file-change-open {i}");
        }
        if let Some(b) = &self.margin.blamed {
            let said = match &b.said {
                None => "asking".to_owned(),
                Some(Ok(blame)) if blame.commit.is_empty() => "uncommitted".to_owned(),
                Some(Ok(blame)) => format!("{} {}", blame.author, blame.summary),
                Some(Err(issue)) => format!("{issue:?}"),
            };
            let _ = writeln!(out, "file-blame {} {said}", b.line + 1);
        }
    }
}

fn px(b: Bounds, n: f64) -> i32 {
    (b.scale * n).round() as i32
}

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::sidebar::Rect;

    #[test]
    fn changes_against_the_last_commit_are_found_line_by_line() {
        let old = "a\nb\nc\nd\ne\n";
        assert_eq!(hunks(old, old), vec![]);
        // Added, changed and taken away, each in its place.
        let new = "a\nB\nc\nx\nd\n";
        assert_eq!(
            hunks(old, new),
            vec![
                Hunk { start: 1, count: 1, old: vec!["b".into()] },
                Hunk { start: 3, count: 1, old: vec![] },
                Hunk { start: 5, count: 0, old: vec!["e".into()] },
            ]
        );
        // Far apart, past what is compared, it is one change.
        let many: String = (0..3000).map(|n| format!("{n}\n")).collect();
        let other: String = (0..3000).map(|n| format!("x{n}\n")).collect();
        assert_eq!(hunks(&many, &other).len(), 1);
        assert_eq!(ago(0, 59), "just now");
        assert_eq!(ago(0, 3 * 2_592_000), "3 months ago");
    }

    /// The last row in sight can stand half under the file's foot, and so
    /// does its bar: never over what the window has below the file.
    #[test]
    fn the_bar_of_a_changed_line_ends_where_the_file_does() {
        let text: String = (0..60).map(|n| format!("line {n}\n")).collect();
        let mut files = Files::empty(1, "/w/orbit".into(), crate::app::connection::Connection::new(None, false));
        files.editor = Some(super::super::editor::Editor::new(files::Document { path: "a.txt".into(), text, revision: [5; 32], crlf: false, editable: true, created: 0 }, 1));
        files.margin.hunks = vec![Hunk { start: 0, count: 60, old: vec![] }];
        let theme = crate::app::theme::Theme::named("dark").unwrap();
        for height in 600..640 {
            let area = Rect { x: 40, y: 20, width: 900, height };
            let mut clip: Option<Rect> = None;
            for mark in files.scene(Bounds::new(&files, area, 2.), &theme, true).marks {
                match mark {
                    Mark::Clip(to) => clip = to,
                    Mark::Rect { y, height, .. } => {
                        let end = (y + i32::from(height)).min(clip.map_or(i32::MAX, |clip| clip.y + clip.height));
                        assert!(end <= area.y + area.height, "{height}");
                    }
                    _ => {}
                }
            }
        }
    }
}
