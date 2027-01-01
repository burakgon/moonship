use super::*;
use crate::{
    app::theme::{DARK, LIGHT, OLED},
    review::Patch,
};

fn file(path: &str) -> File {
    File { path: path.into(), status: 'M', staged: false, from: None }
}

fn diff(path: &str, version: u8, text: &str) -> Diff {
    Diff::read(Patch { file: file(path), text: text.into(), digest: [version; 32] }).unwrap()
}

const FIRST: &str = "@@ -3,3 +3,3 @@ fn draw() {\n-old\n+new\n same\n";
/// The same with lines before it and after.
const LATER: &str = "@@ -1,7 +1,9 @@\n one\n+two\n+three\n-old\n+new\n same\n more\n";
/// The line is another one.
const OTHER: &str = "@@ -3,3 +3,3 @@ fn draw() {\n-old\n+newer\n same\n";

fn empty() -> Changes {
    let home = Home { terminal: 4, workspace: "orbit".into(), of: "orbit".into(), name: None, short: String::new(), folder: "/orbit".into(), call: Call::list(4, "/orbit") };
    Changes::new(home, Connection::default(), 0)
}

/// A page of three files, each read as `FIRST`.
fn sample() -> Changes {
    let mut ui = empty();
    let files = ["README.md", "src/İş.rs", "src/pane.rs"].map(file).into();
    ui.listed(Arc::new(List { root: "/orbit".into(), branch: "work".into(), files }));
    for at in 0..3 {
        ui.arrived(at, Ok(diff(["README.md", "src/İş.rs", "src/pane.rs"][at], 1, FIRST)), false);
    }
    ui.focus(1);
    ui
}

fn lay_out(ui: &mut Changes, width: i32, height: i32, scale: f64) -> scene::Geometry {
    let g = ui.geometry(Rect { x: 0, y: 0, width, height }, scale);
    ui.fit(&g);
    ui.geometry(Rect { x: 0, y: 0, width, height }, scale)
}

fn words(ui: &mut Changes) -> String {
    let g = lay_out(ui, 1200, 800, 1.);
    ui.scene(&g, &OLED, true, true).words.unwrap()
}

fn note(ui: &mut Changes, line: usize, text: &str) {
    ui.select(line, false);
    ui.write(None);
    ui.writing_mut().unwrap().body.insert(text);
    ui.save_note();
    ui.keep_notes();
}

/// A folder of the test's own for what is kept, the project's store of
/// notes among it.
fn own_store(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("ms-diff-notes-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    crate::app::kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
    folder
}

/// It goes, once nobody writes there any more.
fn gone(folder: std::path::PathBuf) {
    crate::app::kept::settle();
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_note_goes_along_with_its_lines_and_says_when_they_are_gone() {
    let folder = own_store("lines");
    let mut ui = sample();
    note(&mut ui, 2, "Is this meant?");
    assert_eq!((ui.review.notes[0].title.as_str(), ui.selected), ("src/İş.rs#3", None));
    // An agent writes more above it. Nothing is asked of the person.
    ui.arrived(1, Ok(diff("src/İş.rs", 2, LATER)), true);
    assert_eq!((ui.review.notes[0].start, ui.review.notes[0].title.as_str()), (5, "src/İş.rs#4"));
    assert!(words(&mut ui).contains("\nchange-note 0 ") && !words(&mut ui).contains("its lines changed"));
    // It changes the line itself: the note stays, and what it was about.
    ui.arrived(1, Ok(diff("src/İş.rs", 3, OTHER)), true);
    assert!(words(&mut ui).contains(" Is this meant? | its lines changed\n"), "{}", words(&mut ui));
    ui.keep_notes();
    let sent = ui.noted().unwrap();
    assert!(sent.contains("\n1. src/İş.rs#4\n> +new\n\nIs this meant?\n"), "{sent}");
    // And back again, as after an undo.
    ui.arrived(1, Ok(diff("src/İş.rs", 4, FIRST)), true);
    assert!(!ui.review.notes[0].lost && ui.review.notes[0].start == 2);
    gone(folder);
}

#[test]
fn nothing_is_taken_from_under_the_hands() {
    let mut ui = sample();
    lay_out(&mut ui, 1200, 800, 1.);
    // The chosen lines are in the new version too: they stay chosen.
    ui.select(2, false);
    ui.arrived(1, Ok(diff("src/İş.rs", 2, LATER)), true);
    assert_eq!((ui.diff.as_ref().unwrap().patch.digest, ui.span()), ([2; 32], Some((5, 5))));
    // They are not: what is in view waits until they are let go of.
    ui.arrived(1, Ok(diff("src/İş.rs", 3, OTHER)), true);
    assert_eq!((ui.diff.as_ref().unwrap().patch.digest, ui.span()), ([2; 32], Some((5, 5))));
    assert_eq!(ui.quoted().unwrap(), "src/İş.rs#4\n> +new\n");
    ui.clear_choice();
    ui.release();
    assert_eq!(ui.diff.as_ref().unwrap().patch.digest, [3; 32]);
    // The same while a note is written: what is typed stays.
    ui.select(2, false);
    ui.write(None);
    ui.writing_mut().unwrap().body.insert("Wait");
    ui.arrived(1, Ok(diff("src/İş.rs", 5, LATER)), true);
    assert_eq!(ui.writing().unwrap().body.field.value, "Wait");
    // The list moves on without the file: its note is kept.
    ui.save_note();
    ui.listed(Arc::new(List { root: "/orbit".into(), branch: "work".into(), files: vec![file("README.md")] }));
    assert_eq!(ui.review.notes.len(), 1);
}

#[test]
fn what_was_typed_for_a_note_is_never_lost() {
    let mut ui = sample();
    ui.select(1, false);
    ui.write(None);
    ui.writing_mut().unwrap().body.insert("Half");
    ui.leave_note();
    assert!(ui.writing().is_none() && ui.review.notes.is_empty());
    ui.select(2, false);
    ui.write(None);
    assert_eq!(ui.writing().unwrap().body.field.value, "", "that is another line");
    ui.writing_mut().unwrap().body.insert("Other");
    // Another note is opened meanwhile: this one is kept.
    ui.select(1, false);
    ui.write(None);
    assert_eq!((ui.writing().unwrap().body.field.value.as_str(), ui.review.notes.len()), ("Half", 1));
    // Another file's lines are chosen, and the first file's again.
    ui.focus(2);
    assert!(ui.writing().is_none());
    ui.focus(1);
    assert_eq!(ui.writing().unwrap().body.field.value, "Half");
    // Too much is said, and stays to be made shorter.
    ui.writing_mut().unwrap().body.insert(&"a".repeat(crate::consult::QUESTION - 4));
    ui.save_note();
    assert!(ui.writing().unwrap().problem.is_some() && ui.review.notes.len() == 1);
}

// Replaced in 0.31: closed reviews no longer keep notes by workspace; the
// project's store does, which the test below and `line_notes`' tests hold.
#[test]
fn a_closed_review_leaves_its_notes_and_what_was_typed_in_the_store_and_one_resolved_stays_resolved_in_the_diff() {
    let folder = own_store("closed");
    let mut ui = sample();
    note(&mut ui, 2, "Kept");
    ui.select(1, false);
    ui.write(None);
    ui.writing_mut().unwrap().body.insert("Typed, not added");
    let mut books = Notebooks::default();
    books.store(ui);
    // Another review of the same folder: the note, and the typed words
    // again for the same lines.
    let mut ui = sample();
    books.restore(&mut ui);
    let words = |ui: &Changes| ui.review.notes.iter().map(|note| note.body.clone()).collect::<Vec<_>>();
    assert_eq!(words(&ui), ["Kept"]);
    ui.select(1, false);
    ui.write(None);
    assert_eq!(ui.writing().unwrap().body.field.value, "Typed, not added");
    ui.leave_note();
    // Resolved in the list of notes: the diff has it resolved, folded,
    // and the store keeps it.
    let place = ui.notes_store().unwrap();
    let id = ui.review.notes[0].id;
    assert!(crate::app::line_notes::resolve(&place, id, true));
    ui.keep_notes();
    assert!(ui.review.notes.len() == 1 && ui.review.notes[0].resolved);
    assert_eq!(crate::app::line_notes::with(&place, |book| book.notes.len()), 1);
    gone(folder);
}

/// Every press lands in the page, at any size, on any file: a row number
/// is never kept across a refill, nor an index taken past an end (the app
/// ends on a panic).
#[test]
fn every_control_is_in_the_page_at_every_size() {
    // Its note is kept in a store of its own, not in one the others read.
    let folder = own_store("every-size");
    let mut ui = sample();
    note(&mut ui, 2, "Look here, please. It says more than fits in one row of a small window.");
    ui.agent = Some("Claude Code".into());
    // A long added file, a picture that could not be read, one still read.
    let long = format!("new file mode 100644\n@@ -0,0 +1,90 @@\n{}", (0..90).map(|n| format!("+line {n} {}\n", "word ".repeat(n % 30))).collect::<String>());
    let added = File { path: "src/idle.rs".into(), status: 'A', staged: false, from: None };
    let files = vec![file("README.md"), file("src/İş.rs"), file("src/pane.rs"), added.clone(), file("assets/moon.png"), file("src/late.rs")];
    ui.listed(Arc::new(List { root: "/orbit".into(), branch: "work".into(), files }));
    ui.arrived(3, Diff::read(Patch { file: added, text: long, digest: [7; 32] }), false);
    ui.arrived(4, Err("This file has no lines to show."), false);
    for (scale, theme) in [(1., LIGHT), (1.25, DARK), (2., OLED)] {
        for (width, height) in [(308., 190.), (560., 420.), (900., 600.), (1736., 1100.)] {
            let (width, height) = ((width * scale) as i32, (height * scale) as i32);
            for what in ["", "split", "wrap", "chosen", "note", "find", "folded"] {
                ui.split = what == "split";
                WRAP.store(what == "wrap", Relaxed);
                ui.clear_choice();
                ui.leave_note();
                ui.find.close();
                for section in &mut ui.sections {
                    section.open = what != "folded";
                }
                ui.dirty = true;
                match what {
                    "chosen" => ui.select(1, false),
                    "note" => {
                        ui.select(1, false);
                        ui.write(None);
                        ui.writing_mut().unwrap().body.insert("Text\nof\nmany\nrows\nfor\na\nnote");
                    }
                    "find" => {
                        ui.find.open = true;
                        ui.find.field.insert("line", false);
                    }
                    _ => {}
                }
                for top in [0., 300., 1e9] {
                    ui.top = top;
                    let g = lay_out(&mut ui, width, height, scale);
                    let scene = ui.scene(&g, &theme, true, true);
                    let about = format!("{what} {width}×{height} @{scale} at {top}");
                    for &(action, r) in &scene.hits {
                        assert!(r.x >= 0 && r.y >= 0 && r.x + r.width <= width && r.y + r.height <= height, "{action:?} {r:?} {about}");
                    }
                    let there = |action: Action| scene.hits.iter().any(|(hit, _)| *hit == action);
                    assert!(there(Action::More), "{about}");
                    assert!(what != "chosen" || top > 0. || height < 400 || there(Action::Comment), "{about}");
                }
            }
        }
    }
    WRAP.store(false, Relaxed);
    gone(folder);
}

/// While Find is open an agent writes a file that stands before the others:
/// what was found is no longer looked for in the letters of the file that is
/// in its place now, one of which was cut in half, and the window was gone.
#[test]
fn a_file_that_comes_before_the_others_while_find_is_open_is_drawn() {
    let folder = own_store("before");
    let mut ui = sample();
    ui.arrived(0, Ok(diff("README.md", 2, "@@ -3,3 +3,3 @@\n-old\n+ğğğğ\n same\n")), false);
    ui.find.open = true;
    ui.find.field.insert("new", false);
    ui.find_more(1);
    let found = words(&mut ui);
    assert!(found.contains("\nchange head 1 ") && found.contains("ğğğğ"), "{found}");
    let files = ["AGENTS.md", "README.md", "src/İş.rs", "src/pane.rs"].map(file).into();
    ui.listed(Arc::new(List { root: "/orbit".into(), branch: "work".into(), files }));
    assert!(words(&mut ui).contains("\nchange head 3 "));
    gone(folder);
}

/// Of a few small files the one gone to is read first, while the page is
/// still too short to scroll: the others come in above it, and it is in
/// sight all the same.
#[test]
fn the_file_gone_to_stays_in_sight_as_the_files_above_it_come_in() {
    let names = ["a.rs", "b.rs", "c.rs", "d.rs"];
    let text = format!("@@ -1,16 +1,16 @@\n{}-old\n+new\n", " same\n".repeat(15));
    let mut ui = empty();
    ui.listed(Arc::new(List { root: "/orbit".into(), branch: "work".into(), files: names.map(file).into() }));
    let ((_sent, rx), (want, _wanted)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    ui.reading = Some(page::Loader { rx, want, renews: false });
    ui.goal = Some(("d.rs".into(), None));
    for at in [3, 0, 1, 2] {
        ui.arrived(at, Ok(diff(names[at], 1, &text)), false);
        let said = words(&mut ui);
        let head = place_of(&said, "change head 3").unwrap_or_else(|| panic!("after {}: {said}", names[at]));
        assert!(head.y + head.height < 800 && said.contains("+new"), "after {}: {said}", names[at]);
    }
}

/// With its head at the page's top a file stays there when an agent writes
/// one that stands before it.
#[test]
fn the_file_at_the_top_stays_there_as_another_comes_before_it() {
    let text = format!("@@ -1,41 +1,41 @@\n{}-old\n+new\n", " same\n".repeat(40));
    let mut ui = empty();
    let list = |names: &[&str]| Arc::new(List { root: "/orbit".into(), branch: "work".into(), files: names.iter().map(|name| file(name)).collect() });
    ui.listed(list(&["b.rs", "c.rs", "d.rs"]));
    for (at, name) in ["b.rs", "c.rs", "d.rs"].into_iter().enumerate() {
        ui.arrived(at, Ok(diff(name, 1, &text)), false);
    }
    lay_out(&mut ui, 1200, 800, 1.);
    ui.top = ui.layout.top_of(1);
    ui.listed(list(&["a.rs", "b.rs", "c.rs", "d.rs"]));
    lay_out(&mut ui, 1200, 800, 1.);
    assert_eq!(ui.front().map(|at| ui.sections[at].file.path.as_str()), Some("c.rs"));
}

/// Where a seam of the page is drawn, from what it says of itself.
fn place_of(said: &str, seam: &str) -> Option<Rect> {
    let line = said.lines().find(|line| line.starts_with(&format!("{seam} ")))?;
    let numbers: Vec<i32> = line[seam.len() + 1..].split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    Some(Rect { x: numbers[0], y: numbers[1], width: numbers[2], height: numbers[3] })
}

/// The head names the source and what changed, with "…" alone at its
/// right; Find is a row under it, with its field, the matches before and
/// after, and Done, over the files.
#[test]
fn the_head_names_the_source_and_find_is_a_row_under_it() {
    let folder = own_store("head");
    let mut ui = sample();
    let said = words(&mut ui);
    let (source, summary, more) = (place_of(&said, "change source").unwrap(), place_of(&said, "change summary").unwrap(), place_of(&said, "change more").unwrap());
    assert!(source.x < summary.x && summary.x + summary.width <= more.x, "{said}");
    assert!(said.contains(" 3 files not committed · +3 −3\n"), "{said}");
    for gone in ["change search", "change next", "change previous", "change endfind", "notes-head send"] {
        assert!(place_of(&said, gone).is_none(), "{gone}: {said}");
    }
    ui.find.open = true;
    ui.find.field.insert("new", false);
    let said = words(&mut ui);
    let field = place_of(&said, "change search").unwrap();
    let (before, after, done) = (place_of(&said, "change match-previous").unwrap(), place_of(&said, "change match-next").unwrap(), place_of(&said, "change endfind").unwrap());
    assert!(field.y >= source.y + source.height, "under the head: {said}");
    assert!(field.x + field.width < before.x && before.x < after.x && after.x < done.x, "{said}");
    assert!(said.contains(" Done\n"), "{said}");
    // The files begin under the row.
    let line = place_of(&said, "change head 0").unwrap();
    assert!(line.y >= field.y + field.height, "{said}");
    // Done puts the row away, and the files go up under the head.
    ui.find.close();
    let said = words(&mut ui);
    assert!(place_of(&said, "change search").is_none() && place_of(&said, "change head 0").unwrap().y < line.y, "{said}");
    gone(folder);
}

#[test]
fn what_has_no_lines_is_said_in_words() {
    let mut ui = empty();
    let renamed = File { path: "src/new.rs".into(), from: Some("src/old.rs".into()), staged: false, status: 'R' };
    ui.listed(Arc::new(List { root: String::new(), branch: String::new(), files: vec![renamed.clone(), file("bin.dat")] }));
    let patch = Patch { file: renamed.clone(), digest: [1; 32], text: "similarity index 100%\nrename from src/old.rs\nrename to src/new.rs\n".into() };
    ui.arrived(0, Diff::read(patch), false);
    ui.arrived(1, Err("This file has no lines to show."), false);
    let said = words(&mut ui);
    assert!(said.contains(" R src/new.rs was src/old.rs\n"), "{said}");
    assert!(said.contains(" This file has no lines to show.\n"), "{said}");
}

/// Every file that is not committed says in its head what a press does
/// with all of it: into the commit, or out of it where all of it is there.
#[test]
fn a_files_head_stages_it_or_takes_it_out_again() {
    let mut ui = sample();
    let said = words(&mut ui);
    assert!(!said.contains("Stage File") && !said.contains("Unstage File"), "nothing is told of what is staged: {said}");
    ui.staging = vec![("README.md".into(), Staged::Nothing), ("src/İş.rs".into(), Staged::Part), ("src/pane.rs".into(), Staged::Whole)];
    ui.dirty = true;
    let heads = |ui: &mut Changes| (0..3).map(|at| ui.stages_file(at)).collect::<Vec<_>>();
    assert_eq!(heads(&mut ui), [Some(false), Some(false), Some(true)]);
    let said = words(&mut ui);
    for name in ["change stage-file 0 ", "change stage-file 1 "] {
        assert!(said.lines().any(|line| line.starts_with(name) && line.ends_with(" Stage File")), "{name} {said}");
    }
    assert!(said.lines().any(|line| line.starts_with("change unstage-file 2 ") && line.ends_with(" Unstage File")), "{said}");
    // One change goes in alone, and comes out alone; of a file staged in
    // part, once it is known which are.
    let heads = |ui: &Changes, at: usize| ui.sections[at].diff().unwrap().hunks.iter().map(|&line| ui.stages_hunk(at, line)).collect::<Vec<_>>();
    assert!(heads(&ui, 0).iter().all(|out| *out == Some(false)) && heads(&ui, 2).iter().all(|out| *out == Some(true)), "{:?} {:?}", heads(&ui, 0), heads(&ui, 2));
    assert!(heads(&ui, 1).iter().all(Option::is_none), "{:?}", heads(&ui, 1));
    let all = ui.sections[1].diff().unwrap().patch.text.clone();
    for (staged, unstaged, out) in [("", all.as_str(), false), (all.as_str(), "", true)] {
        ui.halves.insert("src/İş.rs".into(), super::halves::Halves::read(staged, unstaged));
        assert!(heads(&ui, 1).iter().all(|told| *told == Some(out)), "{:?}", heads(&ui, 1));
    }
    assert!(said.contains(" Stage Change") && said.contains(" Unstage Change"), "{said}");
}

/// A press acts on what was drawn under it: where the list of files was
/// made anew between the frame and the press, nothing is pressed, as it
/// could stage or tick another file than the one the person saw.
#[test]
fn a_press_reaches_only_the_file_that_was_drawn_under_it() {
    let mut ui = sample();
    ui.staging = ["README.md", "src/İş.rs", "src/pane.rs"].map(|path| (path.to_owned(), Staged::Nothing)).into();
    ui.dirty = true;
    let g = lay_out(&mut ui, 1200, 800, 1.);
    let scene = ui.scene(&g, &OLED, true, false);
    ui.remember(&scene.hits);
    let (action, rect) = *scene.hits.iter().find(|(action, _)| matches!(action, Action::StageFile(0) | Action::Open(0))).unwrap();
    let (x, y) = (f64::from(rect.x + rect.width / 2), f64::from(rect.y + rect.height / 2));
    assert!(ui.reaches(Some(action), x, y));
    // The list comes again in another order, with no frame since.
    let files = ["src/pane.rs", "README.md", "src/İş.rs"].map(file).into();
    ui.listed(Arc::new(List { root: "/orbit".into(), branch: "work".into(), files }));
    let g = lay_out(&mut ui, 1200, 800, 1.);
    let now = ui.scene(&g, &OLED, true, false).at(x, y);
    assert!(!ui.reaches(now, x, y), "{now:?} is another file's now");
    // A line read anew is another line too.
    let mut ui = sample();
    let g = lay_out(&mut ui, 1200, 800, 1.);
    let scene = ui.scene(&g, &OLED, true, false);
    ui.remember(&scene.hits);
    let (action, rect) = *scene.hits.iter().find(|(action, _)| matches!(action, Action::Line(spot) if spot.file == 1 && spot.line == 2)).unwrap();
    let (x, y) = (f64::from(rect.x + 2), f64::from(rect.y + rect.height / 2));
    ui.arrived(1, Ok(diff("src/İş.rs", 9, OTHER)), true);
    let g = lay_out(&mut ui, 1200, 800, 1.);
    let now = ui.scene(&g, &OLED, true, false).at(x, y);
    assert!(now != Some(action) || !ui.reaches(now, x, y));
}

#[test]
fn two_views_of_one_store_never_take_away_a_note_the_other_added() {
    let folder = own_store("two-views");
    let (mut a, mut b) = (sample(), sample());
    note(&mut a, 2, "One");
    b.keep_notes();
    note(&mut b, 1, "Two, from the other view");
    // The first view, idle since before the second's note, writes one of
    // its own: all three are kept.
    note(&mut a, 3, "Three");
    let place = a.notes_store().unwrap();
    let bodies = |place: &std::path::Path| {
        let mut all = crate::app::line_notes::with(place, |book| book.notes.iter().map(|note| note.body.clone()).collect::<Vec<_>>());
        all.sort();
        all
    };
    assert_eq!(bodies(&place), ["One", "Three", "Two, from the other view"]);
    // One deleted in a view goes; the other view does not give it back,
    // nor takes away what it did not see.
    let at = b.review.notes.iter().position(|note| note.body == "One").unwrap();
    b.review.remove(at);
    b.keep_notes();
    a.keep_notes();
    note(&mut a, 2, "Four");
    assert_eq!(bodies(&place), ["Four", "Three", "Two, from the other view"]);
    b.keep_notes();
    let mut seen: Vec<String> = b.review.notes.iter().map(|note| note.body.clone()).collect();
    seen.sort();
    assert_eq!(seen, ["Four", "Three", "Two, from the other view"]);
    gone(folder);
}

#[test]
fn a_note_on_a_pull_requests_diff_comes_back_with_it() {
    let folder = own_store("pull-request");
    let text = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,2 @@\n one\n+two\n";
    let page = || {
        let home = Home { terminal: 0, workspace: "orbit-pr".into(), of: "orbit-pr".into(), name: None, short: String::new(), folder: String::new(), call: Call::list(0, "") };
        let given = Given { title: "9f3c1a2 Skip frames".into(), patches: split(text), viewed: None, comments: false, filler: None };
        Changes::given(home, Connection::default(), given)
    };
    let mut ui = page();
    note(&mut ui, 1, "Kept with the pull request");
    drop(ui);
    let mut again = page();
    again.keep_notes();
    assert_eq!(again.review.notes.iter().map(|note| note.body.as_str()).collect::<Vec<_>>(), ["Kept with the pull request"]);
    gone(folder);
}

/// Of a workspace with several repositories the page says whose changes it
/// shows, and its last row leads on to the next with changes, going round.
#[test]
fn the_page_says_whose_changes_it_shows_and_leads_on_to_the_next() {
    let folder = own_store("beside");
    let one = |of: &str, files: Option<usize>| Beside { of: of.into(), name: of.into(), short: of.into(), files, shown: None, called: String::new() };
    let all = vec![one("web", Some(3)), one("server", Some(1)), one("docs", Some(0))];
    let mut ui = sample();
    ui.home.of = "web".into();
    // With no other the page is as it always was.
    let (alone, said) = (ui.title(), words(&mut ui));
    assert!(alone == "Uncommitted" && place_of(&said, "change next").is_none(), "{said}");
    (ui.home.name, ui.home.short) = (Some("web".into()), "web".into());
    ui.set_beside(all.clone());
    let said = words(&mut ui);
    assert_eq!(ui.title(), "web · Uncommitted");
    let (next, last) = (place_of(&said, "change next").unwrap(), place_of(&said, "change head 2").unwrap());
    assert!(said.contains(" Next: server, 1 file\n") && next.y > last.y, "{said}");
    assert_eq!(ui.onward(), Some(&all[1]));
    // From the last with changes the first is next, and one without any is
    // passed over.
    ui.home.of = "server".into();
    assert_eq!(ui.onward().map(|one| one.of.as_str()), Some("web"));
    ui.set_beside(vec![one("server", Some(2)), one("docs", Some(0))]);
    assert!(ui.onward().is_none() && place_of(&words(&mut ui), "change next").is_none());
    // A page without files still has the way on.
    let mut none = empty();
    (none.home.of, none.home.name, none.home.short) = ("web".into(), Some("web".into()), "web".into());
    none.listed(Arc::new(List { root: "/orbit".into(), branch: "work".into(), files: Vec::new() }));
    none.set_beside(vec![one("web", Some(0)), one("server", Some(2))]);
    let said = words(&mut none);
    assert!(said.contains(" Next: server, 2 files\n"), "{said}");
    // What stands beside another page's source is not this one's.
    none.set_beside(vec![Beside { shown: Some(Shown::Branch([1; 32])), ..one("web", Some(1)) }, one("server", Some(2))]);
    assert!(none.beside().is_empty() && none.onward().is_none());
    gone(folder);
}

/// The page with a new file of 450 lines in front, all of them chosen.
fn with_a_long_file() -> Changes {
    let mut ui = sample();
    let added = File { path: "src/table.rs".into(), status: 'A', staged: false, from: None };
    let text = format!("new file mode 100644\n@@ -0,0 +1,450 @@\n{}", (0..450).map(|n| format!("+    row({n}),\n")).collect::<String>());
    let files = vec![file("README.md"), file("src/İş.rs"), file("src/pane.rs"), added.clone()];
    ui.listed(Arc::new(List { root: "/orbit".into(), branch: "work".into(), files }));
    ui.arrived(3, Diff::read(Patch { file: added, text, digest: [7; 32] }), false);
    ui.focus(3);
    let first = ui.diff.as_ref().unwrap().first_numbered().unwrap();
    ui.select(first, false);
    ui.select(first + 449, true);
    ui
}

/// The words of its notes, as the next window has them.
fn bodies_after_a_restart(folder: &std::path::Path) -> (Vec<String>, String) {
    crate::app::line_notes::as_after_a_restart(folder);
    let mut next = with_a_long_file();
    next.keep_notes();
    let said = words(&mut next);
    (next.review.notes.iter().map(|note| note.body.clone()).collect(), said.lines().filter(|line| line.contains("notes-unread")).collect())
}

/// A note on lines of a diff is on as many of them as one on a file, and the
/// page says so as the file's does.
#[test]
fn a_note_on_more_lines_than_one_is_on_is_refused_in_words() {
    let folder = own_store("long");
    let mut ui = with_a_long_file();
    ui.write(None);
    assert_eq!((ui.writing().is_none(), ui.notice.map(|(said, _)| said)), (true, Some(crate::app::line_notes::TOO_MANY)));
    // Fifty fewer are as many as it takes.
    let first = ui.diff.as_ref().unwrap().first_numbered().unwrap();
    ui.select(first, false);
    ui.select(first + 399, true);
    ui.write(None);
    ui.writing_mut().unwrap().body.insert("Should this be made by a program?");
    ui.save_note();
    ui.keep_notes();
    assert_eq!(bodies_after_a_restart(&folder), (vec!["Should this be made by a program?".to_owned()], String::new()));
    gone(folder);
}

/// 0.61 took one on as many lines as were chosen, and its next window read
/// none of the project's notes for it. They are all there again, and that one
/// opens where it is, as does one that was only typed.
#[test]
fn a_note_on_more_lines_that_an_earlier_moonship_took_costs_no_other() {
    for typed in [false, true] {
        let folder = own_store(if typed { "long-typed" } else { "long-kept" });
        let mut ui = with_a_long_file();
        let long = ui.snapshot().unwrap();
        note(&mut ui, 2, "Of weeks ago");
        let taken = notes::Note { body: "Should this be made by a program?".into(), id: 7, ..long };
        if typed { ui.review.leave_for_a_test(taken) } else { ui.review.notes.push(taken) }
        ui.keep_notes();
        let (bodies, said) = bodies_after_a_restart(&folder);
        assert!(bodies.contains(&"Of weeks ago".to_owned()) && bodies.len() == if typed { 1 } else { 2 } && said.is_empty(), "{bodies:?} {said}");
        let mut next = with_a_long_file();
        next.keep_notes();
        next.write(None);
        assert_eq!(next.writing().map(|editor| editor.body.field.value.as_str()), Some("Should this be made by a program?"), "{typed}");
        gone(folder);
    }
}

/// A file in which something is no note is said, and what reads is there.
#[test]
fn notes_that_do_not_read_are_said_while_the_others_are_shown() {
    let folder = own_store("cut");
    let mut ui = sample();
    note(&mut ui, 2, "First");
    note(&mut ui, 3, "Second");
    let place = ui.notes_store().unwrap();
    crate::app::line_notes::as_after_a_restart(&folder);
    let whole = std::fs::read(&place).unwrap();
    std::fs::write(&place, &whole[..whole.len() - 20]).unwrap();
    let (bodies, said) = bodies_after_a_restart(&folder);
    assert!(bodies == ["First"] && said.contains(crate::app::line_notes::SOME), "{bodies:?} {said}");
    gone(folder);
}
