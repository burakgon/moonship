//! The files a turn changed, by their names in the line under it: as many as
//! have room there, all of them after a press on "3 more", and under the line
//! what changed in the one that was pressed. Turns that are shown as one tell
//! each file once.

use super::*;
use crate::app::card::{Paint, tint};
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::js::J;
use several::Part;

/// The parts of a turn its rows are: "3 more" and what is only in Changes, the
/// line that says a change is read, and from the last on each of the files.
const MORE: u8 = 19;
const THERE: u8 = 18;
const READS: u8 = 20;
const FILE: u8 = 100;
/// No more than so many are named: twelve are told in each repository.
const MOST: usize = 120;
/// How far a name stands from the edges of what a press takes, and its words
/// from each other.
const EDGE: f64 = 8.;
const APART: f64 = 6.;
/// The widest a name is: of a longer one the end is shown.
const WIDEST: f64 = 220.;
/// The arrow at the end of a button that opens what is under it, with the
/// room before it.
const ARROW: f64 = 13.;
const BEFORE: f64 = 3.;

/// What became of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum How {
    #[default]
    Changed,
    New,
    Gone,
    Moved,
}

/// A file that was changed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct File {
    /// Its way in the folder whose files are kept; where it was before, of
    /// one that was moved.
    pub path: String,
    pub was: Option<String>,
    /// The lines that came and went; none of what is no text.
    pub lines: Option<(u64, u64)>,
    pub how: How,
    /// The repository it is in, and the trees it changed between.
    pub part: Part,
}

impl File {
    fn of(told: &J, part: &Part) -> Option<File> {
        let count = |key: &str| told.num(key).filter(|n| *n >= 0.).map(|n| n as u64);
        let how = match told.str("how") {
            Some("new") => How::New,
            Some("gone") => How::Gone,
            Some("moved") => How::Moved,
            _ => How::Changed,
        };
        Some(File { path: told.str("path")?.to_owned(), was: told.str("was").map(str::to_owned), lines: count("add").zip(count("del")), how, part: part.clone() })
    }

    /// Whether what changed in it can be read here: its ends are kept, and it
    /// has lines, or was moved.
    pub fn opens(&self) -> bool {
        self.part.trees.is_some() && (self.lines.is_some() || self.how == How::Moved)
    }

    /// What there is to say of one none of whose lines changed.
    pub fn unchanged(&self) -> String {
        match (self.how, &self.was) {
            (How::Moved, Some(was)) => format!("It was {} before. Its lines are the same.", visible(was)),
            (How::New, _) => "A new file with nothing in it.".into(),
            (How::Gone, _) => "Deleted. There was nothing in it.".into(),
            _ => "None of its lines changed.".into(),
        }
    }

    /// The same file, in whatever state.
    pub fn same(&self, other: &File) -> bool {
        self.part.place() == other.part.place() && self.path == other.path
    }

    /// Its whole way, and what became of it, as the pointer over it says.
    pub fn told(&self) -> String {
        let path = visible(&self.path);
        match (self.how, &self.was) {
            (How::New, _) => format!("{path}, new"),
            (How::Gone, _) => format!("{path}, deleted"),
            (How::Moved, Some(was)) => format!("{path}, was {}", visible(was)),
            _ => path,
        }
    }
}

/// The files that turns changed.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Files {
    /// Those that are named, with the most lines first.
    pub named: Vec<File>,
    /// How many there are in all.
    pub count: u64,
}

impl Files {
    /// Takes in what a later turn did to a file.
    fn take(&mut self, file: File) {
        let moved = |one: &File| file.how == How::Moved && one.part.place() == file.part.place() && file.was.as_ref() == Some(&one.path);
        let Some(at) = self.named.iter().position(|one| one.same(&file) || moved(one)) else { return self.named.push(file) };
        let one = &mut self.named[at];
        if (one.how, file.how) == (How::New, How::Gone) {
            // It came and went: nothing is left of it.
            self.named.remove(at);
            return;
        }
        one.how = match (one.how, file.how) {
            (How::New, _) => How::New,
            (_, How::Gone) => How::Gone,
            (How::Gone, _) => How::Changed,
            (How::Moved, _) | (_, How::Moved) => How::Moved,
            _ => How::Changed,
        };
        one.lines = one.lines.zip(file.lines).map(|(one, more)| (one.0.saturating_add(more.0), one.1.saturating_add(more.1)));
        one.was = one.was.take().or(file.was);
        one.path = file.path;
        one.part.trees = one.part.trees.take().zip(file.part.trees).map(|((from, _), (_, to))| (from, to));
    }
}

/// The files that `turns`, which are shown as one, changed; none where they
/// changed none, or where one of them does not name its own, as those of an
/// older Moonship do not.
pub fn files(turns: &[&Item]) -> Option<Files> {
    let (mut all, mut more) = (Files::default(), 0);
    for turn in turns {
        for (part, counts) in several::parts(&turn.j).iter().zip(several::counts(&turn.j)) {
            let changed = counts.num("files").filter(|n| *n > 0.).unwrap_or_default() as u64;
            if changed == 0 {
                continue;
            }
            let named: Vec<File> = counts.arr("named").iter().filter_map(|told| File::of(told, part)).collect();
            if named.is_empty() {
                return None;
            }
            more = u64::saturating_add(more, changed.saturating_sub(named.len() as u64));
            named.into_iter().for_each(|file| all.take(file));
        }
    }
    all.count = more.saturating_add(all.named.len() as u64);
    let lines = |file: &File| file.lines.map_or(0, |(add, del)| add.saturating_add(del));
    all.named.sort_by_key(|file| std::cmp::Reverse(lines(file)));
    all.named.truncate(MOST);
    (!all.named.is_empty()).then_some(all)
}

/// What each is called beside the others: its name, with as much of the way
/// to it as tells it from one of the same name in its repository.
fn called(files: &[File]) -> Vec<String> {
    let ways: Vec<Vec<&str>> = files.iter().map(|file| file.path.split('/').collect()).collect();
    let end = |k: usize, n: usize| &ways[k][ways[k].len().saturating_sub(n)..];
    let alone = |k: usize, n: usize| (0..files.len()).all(|other| other == k || files[other].part.place() != files[k].part.place() || end(other, n) != end(k, n));
    (0..files.len()).map(|k| visible(&end(k, (1..=ways[k].len()).find(|&n| alone(k, n)).unwrap_or(ways[k].len())).join("/"))).collect()
}

/// What stands under a turn of the file that was pressed there.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub file: File,
    pub state: State,
}

/// How far what changed in it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Asked,
    /// Asked for, and it takes long.
    Slow,
    /// It is there, or why it cannot be.
    Told,
}

/// The id of what was read of a file of `turn`, as a row has it; and the turn
/// of such a one.
pub fn id(turn: &str) -> String {
    format!("{turn}/changed")
}

pub fn turn_of(id: &str) -> Option<&str> {
    id.strip_suffix("/changed")
}

/// The lines of a patch of one file, without what Git says of it before them:
/// none where none of its lines changed.
pub fn lines(patch: &str) -> Option<&str> {
    let mut at = 0;
    for line in patch.split_inclusive('\n') {
        if line.starts_with("--- ") {
            return Some(&patch[at..]);
        }
        at += line.len();
    }
    None
}

impl Builder<'_> {
    /// What `turns`, shown as one, changed: how much in all, the files by
    /// their names behind it, and what changed in the one that was pressed.
    /// `line` says how far the line goes that they stand in, and where it is;
    /// `beside` is the room for what comes after them there.
    pub(super) fn files(&mut self, turns: &[&Item], files: &Files, line: &mut Option<(f64, f64)>, beside: f64) {
        let turn = turns[0];
        let mut sum = several::Sum { files: files.count, ..Default::default() };
        for one in turns.iter().filter_map(|turn| several::sum(&turn.j)).filter(|one| one.files > 0) {
            (sum.add, sum.del) = (sum.add + one.add, sum.del + one.del);
            let new: Vec<String> = one.within.into_iter().filter(|name| !sum.within.contains(name)).collect();
            sum.within.extend(new);
        }
        let shown = self.opened.file.get(&turn.id);
        if let ([file], 1) = (files.named.as_slice(), files.count) {
            let name = called(&files.named).swap_remove(0) + if file.how == How::Gone { " deleted" } else { "" };
            let (opens, act) = if file.opens() { (Some(shown.is_some_and(|shown| shown.file.same(file))), Act::File(turn.id.clone(), 0)) } else { (None, Act::FileThere(turn.id.clone(), 0)) };
            self.summed_up(turn, &sum, Some(name), opens, act, line);
        } else {
            self.summed_up(turn, &sum, None, None, Act::Changes(turn.id.clone()), line);
            self.named(turn, files, line, beside);
        }
    }

    /// The button with how much a turn changed, or with the name of the one
    /// file it did. `opens`: whether that stands open under it, where a press
    /// opens it there.
    pub(super) fn summed_up(&mut self, turn: &Item, sum: &several::Sum, file: Option<String>, opens: Option<bool>, act: Act, line: &mut Option<(f64, f64)>) {
        let least = 11. + 14. + 8. + 11. + if opens.is_some() { BEFORE + ARROW } else { 0. };
        let lines = |add, del| counted(add, del).iter().map(|(words, _)| 8. + text::wide(Style::Entry, words)).sum::<f64>();
        // In a narrow pane at the largest letters the files stand alone.
        let room = self.width - least - text::wide(Style::Entry, &of_files(sum.files));
        let (add, del) = if lines(sum.add, sum.del) <= room { (sum.add, sum.del) } else { (0, 0) };
        let rest = least + lines(add, del);
        // Of a long name the end: what ran has its room beside it.
        let file = file.map(|name| text::folder(&name, Style::Entry, (self.width - rest).min(NAMED)));
        let wide = |place: &str| rest + text::wide(Style::Entry, &changed(sum.files, file.as_deref(), place));
        let place = sum.place(|place| wide(place) <= self.width);
        let width = wide(&place);
        self.under_turn(turn, line, 2, (width, LINE), Body::Summary { files: sum.files, file, place, add, del, open: opens }, act);
    }

    /// The names of `files` after that button.
    fn named(&mut self, turn: &Item, files: &Files, line: &mut Option<(f64, f64)>, beside: f64) {
        let within = files.named.iter().any(|file| file.part.place() != files.named[0].part.place());
        let shown = self.opened.file.get(&turn.id);
        let open = |file: &File| shown.is_some_and(|shown| shown.file.same(file));
        let chips: Vec<(Body, f64)> = called(&files.named)
            .iter()
            .zip(&files.named)
            .map(|(name, file)| {
                let place = if within { several::called(&turn.j, &file.part.name) } else { String::new() };
                let place = if file.how == How::Gone { format!("{place} deleted").trim_start().to_owned() } else { place };
                let (add, del) = file.lines.unwrap_or_default();
                let words = text::folder(name, Style::Entry, WIDEST.min(self.width - 2. * EDGE));
                let wide = wide(&words, &place, (add, del));
                (Body::Named { words, place, add, del, open: open(file) }, wide)
            })
            .collect();
        let all = self.opened.named.contains(&turn.id);
        let rest = |shown: usize| format!("{} more", files.count - shown as u64);
        let takes = |shown: usize| chips[..shown].iter().map(|(_, wide)| BESIDE + wide).sum::<f64>() + if shown as u64 == files.count { 0. } else { BESIDE + wide(&rest(shown), "", (0, 0)) };
        let fits = |room: f64| (1..=chips.len()).rev().find(|&shown| takes(shown) <= room);
        let end = line.map_or(0., |(_, end)| end);
        // With what comes after them; or up to the end of the line; or in one
        // of their own.
        let fit = fits(self.width - end - beside).or_else(|| fits(self.width - end)).or_else(|| fits(self.width + BESIDE)).unwrap_or(1);
        // The one that stands open is always there.
        let least = files.named.iter().position(open).map_or(0, |at| at + 1);
        let shown = if all { chips.len() } else { fit.max(least) };
        for (k, (body, wide)) in chips.into_iter().take(shown).enumerate() {
            let act = if files.named[k].opens() { Act::File(turn.id.clone(), k) } else { Act::FileThere(turn.id.clone(), k) };
            self.under_turn(turn, line, FILE + k as u8, (wide, LINE), body, act);
        }
        let left = files.count - shown as u64;
        let mut says = |part: u8, words: String, act: Act| {
            let wide = wide(&words, "", (0, 0));
            self.under_turn(turn, line, part, (wide, LINE), Body::Named { words, place: String::new(), add: 0, del: 0, open: false }, act);
        };
        if all && left > 0 {
            says(THERE, format!("{left} more in Changes"), Act::Changes(turn.id.clone()));
        }
        if all && fit < shown {
            says(MORE, "Fewer".into(), Act::Named(turn.id.clone()));
        } else if !all && left > 0 {
            // Past those that are named the rest is in Changes alone.
            says(MORE, rest(shown), if shown == files.named.len() { Act::Changes(turn.id.clone()) } else { Act::Named(turn.id.clone()) });
        }
    }

    /// What changed in the file of `turn` that was pressed, right under the
    /// names.
    pub(super) fn pressed_file(&mut self, turn: &Item) {
        let Some(shown) = self.opened.file.get(&turn.id) else { return };
        let told = self.c.get(&id(&turn.id)).filter(|_| shown.state == State::Told);
        match told {
            None if shown.state == State::Slow => {
                self.y += 4.;
                self.push(turn, READS, Kind::Box, 24., EDGE, self.width - EDGE, Body::Other { title: "Reading what changed…".into() }, None);
            }
            None => {}
            Some(told) if told.str("why").is_empty() => {
                self.y += 4.;
                // As wide as the column: it is under no step.
                self.change(told, -25.);
            }
            Some(told) => {
                let how = Lay::Why(self.width - EDGE);
                let laid = self.laid(told, 9, how);
                self.y += 4.;
                self.push(told, 9, Kind::Box, laid.height + 8., EDGE, self.width - EDGE, Body::Thought { laid }, None);
                self.laid_by(how);
            }
        }
    }
}

/// How wide a name is with all that stands behind it.
fn wide(words: &str, place: &str, (add, del): (u64, u64)) -> f64 {
    let behind = counted(add, del).into_iter().map(|(lines, _)| lines).chain((!place.is_empty()).then(|| place.to_owned()));
    2. * EDGE + text::wide(Style::Entry, words) + behind.map(|words| APART + text::wide(Style::Entry, &words)).sum::<f64>()
}

/// Paints the arrow of a button that opens what is under it.
pub fn paint_arrow(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, open: bool) {
    p.sized(Rect { x: r.x + r.width - p.px(8. + ARROW), width: p.px(ARROW), ..r }, if open { Icon::Up } else { Icon::Right }, ARROW, t.chrome.tertiary);
}

/// Paints a name, where it is and its lines; one that is open has the ground
/// of a button that is pressed.
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, (words, place, lines): (&str, &str, (u64, u64)), open: bool, lit: bool) {
    let c = &t.chrome;
    if open || lit {
        p.fill(r, 9., tint(c.label, if open { 0x1c } else { 0x0f }));
    }
    let behind = counted(lines.0, lines.1).into_iter().map(|(words, came)| (words, c.status[if came { 3 } else { 4 }]));
    let name = (words.to_owned(), if open || lit { c.label } else { c.secondary });
    let place = (!place.is_empty()).then(|| (place.to_owned(), c.tertiary));
    let mut at = r.x + p.px(EDGE);
    for (words, ink) in std::iter::once(name).chain(place).chain(behind) {
        let wide = text::wide(Style::Entry, &words);
        p.text(Rect { x: at, width: p.px(wide) + 2, ..r }, &words, Style::Entry, Align::Start, ink);
        at += p.px(wide + APART);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::conversation;
    use super::*;

    const DIFF: &str = "--- a/src/search.ts\n+++ b/src/search.ts\n@@ -1 +1,2 @@\n-one\n+two\n+three\n";

    /// The first of two turns that are shown as one, or one alone, with its
    /// answer: how many files it changed, those it names and what else is told
    /// of it.
    fn turn(n: usize, files: usize, named: &str, more: &str) -> String {
        let at = 10 * n;
        format!(
            r#"{{"id":"t{n}","kind":"turn","at":{at},"began":{n}000,"ms":2000,"end":"done","files":{files},"add":{},"del":3{named}{more}}},{{"id":"s{n}","kind":"step","turn":"t{n}","at":{},"verb":"read","title":"Read","what":"a.rs","state":"done"}},{{"id":"x{n}","kind":"text","turn":"t{n}","at":{},"text":"Mended."}}"#,
            files * 10,
            at + 1,
            at + 2
        )
    }

    fn file(path: &str, add: u64, del: u64) -> String {
        format!(r#"{{"path":"{path}","add":{add},"del":{del}}}"#)
    }

    fn named(files: &[String]) -> String {
        format!(r#","named":[{}]"#, files.join(","))
    }

    fn kept(n: usize) -> String {
        format!(r#","checkpoint":{{"before":"b{n}","after":"a{n}"}}"#)
    }

    fn told(turns: &[String]) -> Conversation {
        conversation(&[&format!(r#"{{"n":1,"set":[{}]}}"#, turns.join(","))])
    }

    fn of(c: &Conversation) -> Files {
        let turns: Vec<&Item> = c.items.iter().filter(|item| item.kind == "turn").collect();
        files(&turns).unwrap_or_default()
    }

    /// The rows under the turns, in the order they stand in, each with where
    /// it is.
    fn under(c: &Conversation, opened: &Opened, width: f64) -> Vec<Row> {
        let built = build(c, &mut Cache::default(), opened, width, 90_000.);
        let last = built.rows.iter().rposition(|row| matches!(row.body, Body::Text { .. })).unwrap();
        built.rows[last + 1..].iter().filter(|row| !matches!(row.body, Body::Foot { .. })).cloned().collect()
    }

    fn says(rows: &[Row]) -> Vec<String> {
        rows.iter().map(words).collect()
    }

    fn five() -> Vec<String> {
        [("src/search.ts", 120, 14), ("src/list.ts", 60, 2), ("src/cache.ts", 9, 0), ("docs/guide.md", 4, 1), ("web/list.ts", 1, 1)].map(|(path, add, del)| file(path, add, del)).to_vec()
    }

    #[test]
    fn as_many_files_as_have_room_stand_by_name_behind_how_much_was_changed() {
        let c = told(&[turn(1, 5, &named(&five()), &kept(1))]);
        let mut opened = Opened::default();
        let all = under(&c, &opened, 2000.);
        assert_eq!(says(&all), ["5 files +50 −3", "search.ts +120 −14", "src/list.ts +60 −2", "cache.ts +9", "guide.md +4 −1", "web/list.ts +1 −1"]);
        // As wide as so many of them are, and how many more there are.
        let room = |shown: usize, more: &str| all[shown].x + all[shown].width + BESIDE + wide(more, "", (0, 0)) + 0.5;
        let line = |rows: &[Row], width: f64| rows.iter().all(|row| row.y == rows[0].y) && rows.windows(2).all(|two| two[0].x + two[0].width <= two[1].x) && rows.iter().all(|row| row.x + row.width <= width);
        let width = room(3, "2 more");
        let rows = under(&c, &opened, width);
        assert_eq!(says(&rows), ["5 files +50 −3", "search.ts +120 −14", "src/list.ts +60 −2", "cache.ts +9", "2 more"]);
        assert!(line(&all, 2000.) && line(&rows, width), "{rows:?}");
        assert_eq!(rows.iter().map(|row| row.act.clone().unwrap()).collect::<Vec<_>>(), [Act::Changes("t1".into()), Act::File("t1".into(), 0), Act::File("t1".into(), 1), Act::File("t1".into(), 2), Act::Named("t1".into())]);
        // All of them once that is pressed, on as many lines as they need.
        opened.toggle(rows[4].act.as_ref().unwrap());
        let rows = under(&c, &opened, width);
        assert_eq!(says(&rows)[3..], ["cache.ts +9", "guide.md +4 −1", "web/list.ts +1 −1", "Fewer"]);
        assert!(rows[6].y > rows[0].y && rows.iter().all(|row| row.x + row.width <= width));
        opened.toggle(rows[6].act.as_ref().unwrap());
        assert_eq!(under(&c, &opened, width).len(), 5);
        // What ran stands beside them, and has its room there.
        let c = told(&[turn(1, 5, &named(&five()), &(kept(1) + r#","ran":{"line":"passed","about":"tests","n":48}"#))]);
        let ran = under(&c, &opened, 2000.).pop().unwrap();
        let width = room(2, "3 more") + BESIDE + ran.width;
        let rows = under(&c, &opened, width);
        assert_eq!(says(&rows), ["5 files +50 −3", "search.ts +120 −14", "src/list.ts +60 −2", "3 more", "48 tests passed"]);
        assert!(line(&rows, width), "{rows:?}");
    }

    #[test]
    fn in_a_narrow_pane_the_names_have_a_line_of_their_own() {
        let long = [file("crates/a-name-that-goes-on-for-longer-than-anyone-would-read-it/ünlü-adıyla-dosya.rs", 900, 80), file("b.rs", 2, 1), file("c.rs", 2, 1)];
        for (files, count) in [(five(), 5), (long.to_vec(), 3)] {
            let c = told(&[turn(1, count, &named(&files), &(kept(1) + r#","ran":{"line":"passed","about":"tests","n":48}"#))]);
            for width in [220., 260., 300., 340., 420.] {
                for opened in [Opened::default(), Opened { named: ["t1".to_owned()].into(), ..Opened::default() }] {
                    let rows = under(&c, &opened, width);
                    let names = rows.iter().filter(|row| (FILE..).contains(&row.part)).count();
                    assert!(names >= 1 && rows.iter().all(|row| row.x >= 0. && row.x + row.width <= width + 0.5), "{width}: {rows:?}");
                    // None lies over another.
                    for (k, one) in rows.iter().enumerate() {
                        assert!(rows[k + 1..].iter().all(|other| other.y >= one.y + one.height || other.y == one.y && other.x >= one.x + one.width), "{width}: {rows:?}");
                    }
                }
            }
        }
    }

    /// The one file a turn changed is the button itself, and one of no lines,
    /// a picture, is seen in Changes.
    #[test]
    fn one_file_alone_opens_at_its_button() {
        let c = told(&[turn(1, 1, &named(&[file("src/search.ts", 12, 4)]), &kept(1))]);
        let opens = |c: &Conversation, opened: &Opened| under(c, opened, 700.).iter().map(|row| (words(row), row.act.clone().unwrap(), if let Body::Summary { open, .. } = &row.body { *open } else { panic!() })).collect::<Vec<_>>();
        let press = Act::File("t1".into(), 0);
        assert_eq!(opens(&c, &Opened::default()), [("search.ts +10 −3".into(), press.clone(), Some(false))]);
        let mut opened = Opened::default();
        opened.file.insert("t1".into(), Shown { file: of(&c).named.remove(0), state: State::Asked });
        assert_eq!(opens(&c, &opened)[0].2, Some(true));
        let there = Act::FileThere("t1".into(), 0);
        for (how, name) in [(r#"{"path":"img/icon.png"}"#, "icon.png"), (r#"{"path":"img/icon.png","how":"gone"}"#, "icon.png deleted")] {
            let c = told(&[turn(1, 1, &named(&[how.into()]), &kept(1))]);
            assert_eq!(opens(&c, &Opened::default()), [(format!("{name} +10 −3"), there.clone(), None)]);
        }
        // Nor can one be read of which no trees are kept.
        let c = told(&[turn(1, 1, &named(&[file("src/search.ts", 12, 4)]), "")]);
        assert_eq!(opens(&c, &Opened::default())[0].1, there);
    }

    /// A turn whose program names none has the button it had.
    #[test]
    fn a_turn_that_names_no_file_says_how_many_it_changed() {
        let c = told(&[turn(1, 5, "", &kept(1))]);
        assert_eq!(says(&under(&c, &Opened::default(), 700.)), ["5 files +50 −3"]);
        // One of two that are shown as one does not: then each says its own.
        let c = told(&[turn(1, 2, "", &kept(1)), turn(2, 1, &named(&[file("a.rs", 1, 0)]), &(kept(2) + r#","joins":"t1""#))]);
        assert_eq!(says(&under(&c, &Opened::default(), 700.)), ["2 files +20 −3", "1 file +10 −3"]);
    }

    #[test]
    fn turns_that_are_shown_as_one_name_each_file_once() {
        let joins = |n: usize| kept(n) + r#","joins":"t1""#;
        let first = [file("src/search.ts", 10, 1), r#"{"path":"new.ts","add":3,"del":0,"how":"new"}"#.into(), r#"{"path":"tmp.ts","add":5,"del":0,"how":"new"}"#.into(), file("old.ts", 1, 1), file("kept.ts", 0, 9)];
        let second = [file("src/search.ts", 5, 2), file("new.ts", 1, 1), r#"{"path":"tmp.ts","add":0,"del":5,"how":"gone"}"#.into(), r#"{"path":"moved.ts","was":"old.ts","add":2,"del":0,"how":"moved"}"#.into(), r#"{"path":"gone.ts","add":0,"del":7,"how":"gone"}"#.into()];
        let c = told(&[turn(1, 5, &named(&first), &kept(1)), turn(2, 5, &named(&second), &joins(2))]);
        let files = of(&c);
        let seen: Vec<_> = files.named.iter().map(|file| (file.path.as_str(), file.lines, file.how, file.part.trees.clone().map(|(from, to)| from + &to))).collect();
        assert_eq!(files.count, 5);
        assert_eq!(seen, [
            ("src/search.ts", Some((15, 3)), How::Changed, Some("b1a2".into())),
            ("kept.ts", Some((0, 9)), How::Changed, Some("b1a1".into())),
            ("gone.ts", Some((0, 7)), How::Gone, Some("b2a2".into())),
            ("new.ts", Some((4, 1)), How::New, Some("b1a2".into())),
            ("moved.ts", Some((3, 1)), How::Moved, Some("b1a2".into())),
        ]);
        assert_eq!(files.named[4].was.as_deref(), Some("old.ts"));
        assert_eq!((files.named[2].told(), files.named[3].told(), files.named[4].told()), ("gone.ts, deleted".into(), "new.ts, new".into(), "moved.ts, was old.ts".into()));
        // What was left out of either is only counted.
        let c = told(&[turn(1, 40, &named(&first), &kept(1)), turn(2, 5, &named(&second), &joins(2))]);
        assert_eq!(of(&c).count, 40);
    }

    #[test]
    fn a_file_of_a_name_that_others_have_says_as_much_of_its_way_as_tells_them_apart() {
        let names = |paths: &[&str]| called(&paths.iter().map(|path| File { path: (*path).into(), ..File::default() }).collect::<Vec<_>>());
        assert_eq!(names(&["src/a/mod.rs", "src/b/mod.rs", "src/b/line.rs"]), ["a/mod.rs", "b/mod.rs", "line.rs"]);
        assert_eq!(names(&["mod.rs", "src/mod.rs", "web/src/mod.rs"]), ["mod.rs", "src/mod.rs", "web/src/mod.rs"]);
        // A name that would turn the line around is shown as what it is.
        assert!(!names(&["a\u{202e}gpj.rs"])[0].contains('\u{202e}'));
    }

    /// In a project of several repositories each file says which it is in.
    #[test]
    fn the_files_of_several_repositories_say_where_they_are() {
        let place = r#","checkpoint":{"id":"1","name":"web","folder":"/orbit/web","before":"b1","after":"a1","others":[{"id":"2","name":"server","folder":"/orbit/server","before":"b2","after":"a2","files":2,"add":3,"del":3,"named":[{"path":"src/main.rs","add":2,"del":2},{"path":"old.rs","add":0,"del":1,"how":"gone"}]}]}"#;
        let c = told(&[turn(1, 1, &named(&[file("src/main.rs", 9, 1)]), place)]);
        assert_eq!(says(&under(&c, &Opened::default(), 900.)), ["3 files in web and server +13 −6", "main.rs web +9 −1", "main.rs server +2 −2", "old.rs server deleted −1"]);
        assert_eq!(of(&c).named.iter().map(|file| file.part.trees.clone().unwrap().0).collect::<Vec<_>>(), ["b1", "b2", "b2"]);
    }

    /// What changed in the file that was pressed stands right under the names,
    /// over what ran; until it is there, only what takes long says so.
    #[test]
    fn a_file_that_was_pressed_opens_under_the_names() {
        let ran = r#","ran":{"line":"passed","about":"tests","n":48,"runs":[{"step":"s1","what":"cargo test","state":"passed"}]}"#;
        let mut c = told(&[turn(1, 5, &named(&five()), &(kept(1) + ran))]);
        let mut opened = Opened { ran: ["t1".to_owned()].into(), ..Opened::default() };
        let line = says(&under(&c, &Opened::default(), 700.)).len();
        let mut shown = |c: &Conversation, state: State| {
            // The last of them, which has no room by itself.
            opened.file.insert("t1".into(), Shown { file: of(c).named.remove(4), state });
            let rows = under(c, &opened, 700.);
            let named = rows.iter().filter(|row| (FILE..).contains(&row.part)).count();
            let open: Vec<String> = rows.iter().filter(|row| matches!(row.body, Body::Named { open: true, .. })).map(words).collect();
            assert_eq!((named, open), (5, vec!["web/list.ts +1 −1".to_owned()]));
            rows.iter().skip_while(|row| !matches!(row.body, Body::Ran { .. })).skip(1).map(|row| (words(row).lines().next().unwrap_or_default().to_owned(), row.x)).collect::<Vec<_>>()
        };
        assert!(line < 7);
        assert_eq!(shown(&c, State::Asked).len(), 1);
        assert_eq!(shown(&c, State::Slow)[0].0, "Reading what changed…");
        c.keep_beside(J::obj().with("id", id("t1")).with("kind", "step").with("verb", "edit").with("what", "web/list.ts").with("diff", DIFF));
        let now = shown(&c, State::Told);
        assert_eq!((now.len(), now[0].0.as_str(), now[0].1), (2, "1 − one", 0.));
        c.keep_beside(J::obj().with("id", id("t1")).with("kind", "step").with("why", "None of its lines changed."));
        assert_eq!(shown(&c, State::Told)[0].0, "None of its lines changed.");
        assert_eq!((turn_of("t1/changed"), turn_of("t1")), (Some("t1"), None));
    }

    /// A server its agent left running stands under all the turn came to.
    #[test]
    fn what_goes_on_after_a_turn_stands_after_what_it_changed() {
        let serves = r#","ran":{"line":"passed","about":"tests","n":48}},{"id":"s9","kind":"step","turn":"t1","at":10.5,"verb":"run","title":"Running","what":"npm run dev","state":"doing","background":true,"out":"ready\n""#;
        let c = told(&[turn(1, 5, &named(&five()[..1]), &(kept(1) + serves))]);
        let rows = under(&c, &Opened::default(), 700.);
        assert_eq!(says(&rows)[..2], ["5 files +50 −3", "search.ts +120 −14"]);
        assert_eq!(says(&rows)[rows.len() - 2..], ["Running npm run dev", "ready"]);
        assert!(rows.iter().rev().skip(2).all(|row| row.y < rows[rows.len() - 2].y));
    }

    #[test]
    fn the_lines_of_a_patch_begin_after_what_git_says_of_it() {
        let git = format!("diff --git a/src/search.ts b/src/search.ts\nindex 1..2 100644\n{DIFF}");
        assert_eq!(lines(&git), Some(DIFF));
        assert_eq!(lines("diff --git a/a b/b\nsimilarity index 100%\nrename from a\nrename to b\n"), None);
    }
}
