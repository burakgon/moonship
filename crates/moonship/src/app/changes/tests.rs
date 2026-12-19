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
    let home = Home { terminal: 4, workspace: "orbit".into(), project: "orbit".into(), folder: "/orbit".into(), call: Call::list(4, "/orbit") };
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
}

#[test]
fn a_note_goes_along_with_its_lines_and_says_when_they_are_gone() {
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
    let sent = ui.noted().unwrap();
    assert!(sent.contains("\n1. src/İş.rs#4\n> +new\n\nIs this meant?\n"), "{sent}");
    // And back again, as after an undo.
    ui.arrived(1, Ok(diff("src/İş.rs", 4, FIRST)), true);
    assert!(!ui.review.notes[0].lost && ui.review.notes[0].start == 2);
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

#[test]
fn closed_reviews_keep_their_notes_for_their_workspace() {
    let mut ui = sample();
    note(&mut ui, 2, "Why?");
    let (origin, connection) = (ui.origin(), ui.connection.clone());
    let mut books = Notebooks::default();
    books.store(ui);
    let again = |workspace: &str, connection: &Connection| {
        let mut ui = sample();
        ui.home.workspace = workspace.into();
        ui.connection = connection.clone();
        ui
    };
    for (mut other, kept) in [(again("atlas", &connection), 0), (again("orbit", &Connection::default()), 0), (again("orbit", &connection), 1)] {
        books.restore(&mut other);
        assert_eq!(other.review.notes.len(), kept);
        books.store(other);
    }
    // An agent has them now. They can be brought back.
    books.given(&origin);
    let mut ui = again("orbit", &connection);
    books.restore(&mut ui);
    assert!(ui.review.notes.is_empty() && !ui.review.removed.is_empty());
    ui.review.bring_back();
    assert_eq!(ui.review.notes.len(), 1);
    books.store(ui);
    books.prune(&connection, |workspace| workspace != "orbit");
    let mut ui = again("orbit", &connection);
    books.restore(&mut ui);
    assert!(ui.review.notes.is_empty() && ui.review.removed.is_empty());
}

#[test]
fn notes_are_there_once_the_row_of_a_review_has_its_name_and_those_written_since_stay() {
    let mut kept = sample();
    note(&mut kept, 2, "Kept");
    let connection = kept.connection.clone();
    let mut books = Notebooks::default();
    books.store(kept);
    // Opened as a window has just opened: its row only stands for its
    // Terminals until the computer tells of its workspaces.
    let mut ui = sample();
    (ui.connection, ui.home.workspace) = (connection, "local-1".into());
    books.restore(&mut ui);
    assert!(ui.review.notes.is_empty());
    note(&mut ui, 1, "Since");
    ui.write(Some(0));
    ui.writing_mut().unwrap().body.insert(" then");
    let (edition, sent) = (ui.review.edition, ui.origin());
    ui.home.workspace = "orbit".into();
    books.settle(&mut ui);
    assert!(sent.is(&ui) && ui.origin().is(&ui));
    let words = |ui: &Changes| ui.review.notes.iter().map(|note| note.body.clone()).collect::<Vec<_>>();
    assert_eq!(words(&ui), ["Kept", "Since"]);
    assert!(ui.review.edition > edition);
    ui.save_note();
    assert_eq!(words(&ui), ["Kept", "Since then"]);
}

/// Every press lands in the page, at any size, on any file: a row number
/// is never kept across a refill, nor an index taken past an end (the app
/// ends on a panic).
#[test]
fn every_control_is_in_the_page_at_every_size() {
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
