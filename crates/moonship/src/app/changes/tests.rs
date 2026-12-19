use super::{notes::Place, *};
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

/// A version of a file as a computer answers it, among others that changed.
fn page(path: &str, version: u8, text: &str) -> Result<Page, &'static str> {
    let files = ["README.md", "src/İş.rs", "src/pane.rs"].map(file).into();
    Ok(Page { list: Arc::new(List { root: "/orbit".into(), branch: "work".into(), files }), shown: Some((file(path), Ok(diff(path, version, text)))) })
}

fn want(path: &str) -> Want {
    Want::File(path.into(), None)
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

fn sample() -> Changes {
    let mut ui = empty();
    ui.take(want("src/İş.rs"), false, page("src/İş.rs", 1, FIRST));
    ui
}

fn lay_out(ui: &mut Changes, width: i32, height: i32, scale: f64) -> scene::Geometry {
    let g = ui.geometry(Rect { x: 0, y: 0, width, height }, scale);
    ui.fit(&g);
    ui.geometry(Rect { x: 0, y: 0, width, height }, scale)
}

fn words(ui: &mut Changes) -> String {
    let g = lay_out(ui, 900, 600, 1.);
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
    // An agent writes more above it. Nothing is asked of the user.
    ui.take(want("src/İş.rs"), false, page("src/İş.rs", 2, LATER));
    assert_eq!((ui.review.notes[0].start, ui.review.notes[0].title.as_str()), (5, "src/İş.rs#4"));
    assert!(words(&mut ui).contains("\nchange-note 0 ") && !words(&mut ui).contains("its lines changed"));
    // It changes the line itself: the note stays, and what it was about.
    ui.take(want("src/İş.rs"), false, page("src/İş.rs", 3, OTHER));
    assert!(words(&mut ui).contains(" Is this meant? | its lines changed\n"), "{}", words(&mut ui));
    let sent = ui.noted().unwrap();
    assert!(sent.contains("\n1. src/İş.rs#4\n> +new\n\nIs this meant?\n"), "{sent}");
    // And back again, as after an undo.
    ui.take(want("src/İş.rs"), false, page("src/İş.rs", 4, FIRST));
    assert!(!ui.review.notes[0].lost && ui.review.notes[0].start == 2);
    // In another file there is nothing of it but the button that sends it.
    ui.take(want("src/pane.rs"), false, page("src/pane.rs", 5, FIRST));
    let words = words(&mut ui);
    assert!(!words.contains("change-note") && words.contains(" Send 1 note…\n"), "{words}");
}

#[test]
fn nothing_is_taken_from_under_the_hands() {
    let mut ui = sample();
    lay_out(&mut ui, 900, 600, 1.);
    // The chosen lines are in the new version too: they stay chosen.
    ui.select(2, false);
    ui.take(want("src/İş.rs"), false, page("src/İş.rs", 2, LATER));
    assert_eq!((ui.diff.as_ref().unwrap().patch.digest, ui.span()), ([2; 32], Some((5, 5))));
    // They are not: what is in view waits until they are let go of.
    ui.take(want("src/İş.rs"), false, page("src/İş.rs", 3, OTHER));
    assert_eq!((ui.diff.as_ref().unwrap().patch.digest, ui.span()), ([2; 32], Some((5, 5))));
    assert_eq!(ui.quoted().unwrap(), "src/İş.rs#4\n> +new\n");
    (ui.selected, ui.anchor) = (None, None);
    let newer = ui.newer.take().unwrap();
    ui.put(Want::First, newer);
    assert_eq!(ui.diff.as_ref().unwrap().patch.digest, [3; 32]);
    // The same while a note is written, also when all of it was committed.
    ui.select(2, false);
    ui.write(None);
    ui.writing_mut().unwrap().body.insert("Wait");
    let gone = || Ok(Page { list: Arc::new(List { root: String::new(), branch: String::new(), files: vec![] }), shown: None });
    ui.take(want("src/İş.rs"), false, gone());
    assert_eq!(ui.writing().unwrap().body.field.value, "Wait");
    ui.save_note();
    let newer = ui.newer.take().unwrap();
    ui.put(Want::First, newer);
    assert!(ui.diff.is_none() && words(&mut ui).contains(" İş.rs has no changes any more.\n"), "{}", words(&mut ui));
    assert_eq!(ui.review.notes.len(), 1);
}

#[test]
fn another_version_leaves_the_place_and_another_diff_begins_at_its_top() {
    let long = |from: usize| format!("@@ -1,90 +1,90 @@\n{}", (from..90).map(|n| format!("+line {n}\n")).collect::<String>());
    let mut ui = empty();
    ui.take(want("src/pane.rs"), false, page("src/pane.rs", 1, &long(0)));
    lay_out(&mut ui, 900, 300, 1.);
    ui.scroll = 40.25;
    let top = ui.diff.as_ref().unwrap().lines[ui.top_line()].text.clone();
    ui.take(want("src/pane.rs"), false, page("src/pane.rs", 2, &long(10)));
    lay_out(&mut ui, 900, 300, 1.);
    assert_eq!((ui.diff.as_ref().unwrap().lines[ui.top_line()].text.as_str(), ui.scroll), (top.as_str(), 30.25));
    // The same file in a commit is something else.
    ui.source = Some(Source { key: [9; 32], name: "Draw".into(), branch: false, turn: None });
    ui.take(Want::First, false, page("src/pane.rs", 3, &long(20)));
    lay_out(&mut ui, 900, 300, 1.);
    assert_eq!((ui.scroll, ui.shown()), (0., Some(Shown::Commit([9; 32]))));
    // A read that fails leaves what is there.
    ui.take(want("src/pane.rs"), false, Err(LOST));
    assert!(ui.diff.is_some() && ui.trouble.is_empty());
    ui.take(want("README.md"), false, Err(LOST));
    assert!(ui.diff.is_none() && words(&mut ui).contains(" The computer cannot be reached.\n"));
}

#[test]
fn a_note_belongs_to_the_diff_it_was_written_on() {
    let mut ui = sample();
    note(&mut ui, 2, "On disk");
    let source = |key, branch| Some(Source { key: [key; 32], name: "Draw faster".into(), branch, turn: None });
    ui.source = source(9, false);
    // While the commit is read its diff is not there yet.
    assert_eq!(ui.place().unwrap().from, From::Working);
    ui.take(Want::First, false, page("src/İş.rs", 1, FIRST));
    assert_eq!(ui.notes_here().count(), 0);
    note(&mut ui, 1, "In the commit");
    ui.source = source(7, true);
    ui.take(Want::First, false, page("src/İş.rs", 1, FIRST));
    note(&mut ui, 1, "In all of them");
    assert_eq!(ui.notes_here().map(|(at, _)| at).collect::<Vec<_>>(), [2]);
    // One more commit, and it is still the branch.
    ui.source = source(8, true);
    ui.take(Want::First, false, page("src/İş.rs", 2, LATER));
    assert_eq!(ui.notes_here().map(|(at, _)| at).collect::<Vec<_>>(), [2]);
    let sent = ui.noted().unwrap();
    assert!(sent.contains("2. src/İş.rs#3 (old), in the commit “Draw faster”\n") && sent.contains(", in Draw faster\n"), "{sent}");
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
    // Another file comes in view and goes again.
    ui.take(want("src/pane.rs"), false, page("src/pane.rs", 5, FIRST));
    assert!(ui.writing().is_none() && !ui.typing());
    ui.take(want("src/İş.rs"), false, page("src/İş.rs", 1, FIRST));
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
    assert!(ui.review.notes.is_empty());
    let offers = |ui: &Changes| ui.offers().into_iter().map(|(title, _)| title).collect::<Vec<_>>();
    assert_eq!(offers(&ui), ["Copy Patch", "Copy Path", "Open File", "Next Change", "Previous Change", "Bring Back the Note"]);
    ui.review.bring_back();
    ui.select(1, false);
    assert_eq!(offers(&ui), ["Copy Lines", "Copy Path", "Open File", "Next Change", "Previous Change", "İş.rs#3   Why?", "Delete Note"]);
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
    for _ in 0..3 {
        ui.review.remove(0);
        ui.review.bring_back();
    }
    ui.write(Some(0));
    ui.writing_mut().unwrap().body.insert(" then");
    let (edition, sent) = (ui.review.edition, ui.origin());
    ui.home.workspace = "orbit".into();
    books.settle(&mut ui);
    // Notes that were on their way to an agent meanwhile are this one's.
    assert!(sent.is(&ui) && ui.origin().is(&ui));
    ui.home.terminal += 1;
    assert!(!sent.is(&ui) && ui.origin().is(&ui));
    let words = |ui: &Changes| ui.review.notes.iter().map(|note| note.body.clone()).collect::<Vec<_>>();
    assert_eq!(words(&ui), ["Kept", "Since"]);
    assert!(ui.review.edition > edition);
    ui.save_note();
    assert_eq!(words(&ui), ["Kept", "Since then"]);
}

#[test]
fn every_control_is_in_sight_and_takes_the_press_on_its_middle() {
    let mut ui = sample();
    note(&mut ui, 2, "Look here, please. It says more than fits in one row of a small window.");
    ui.agent = Some("Claude Code".into());
    for (scale, theme) in [(1., LIGHT), (1.25, DARK), (2., OLED)] {
        for (width, height) in [(308., 190.), (340., 500.), (560., 420.), (700., 340.), (1160., 700.)] {
            let (width, height) = ((width * scale) as i32, (height * scale) as i32);
            for (what, split) in [("", false), ("", true), ("chosen", false), ("note", false), ("find", true)] {
                ui.split = split;
                (ui.selected, ui.anchor) = (None, None);
                ui.find.open = what == "find";
                ui.leave_note();
                match what {
                    "chosen" => ui.select(1, false),
                    "note" => {
                        ui.select(1, false);
                        ui.write(None);
                        ui.writing_mut().unwrap().body.insert("Text\nof\nmany\nrows\nfor\na\nnote");
                    }
                    _ => {}
                }
                let g = lay_out(&mut ui, width, height, scale);
                let scene = ui.scene(&g, &theme, true, true);
                let about = format!("{what} {width}×{height} @{scale}");
                for &(action, r) in &scene.hits {
                    assert!(r.x >= 0 && r.y >= 0 && r.x + r.width <= width && r.y + r.height <= height, "{action:?} {r:?} {about}");
                    // A card lies over the lines and over what is under it.
                    if !matches!(action, Action::Line(_) | Action::Note(_) | Action::Body) {
                        let middle = scene.at(f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2));
                        assert_eq!(middle, Some(action), "{about}: {r:?}");
                    }
                }
                let there = |action: Action| scene.hits.iter().any(|(hit, _)| *hit == action);
                assert!(there(Action::More) || what == "find", "{about}");
                assert!(what != "note" || there(Action::Save) && there(Action::Cancel), "{about}");
                assert!(what != "chosen" || there(Action::Comment) && there(Action::Quote), "{about}");
                // The chosen lines stay in sight beside what is said to them.
                if what == "chosen" && height > 300 {
                    let of = |action: Action| scene.hits.iter().find(|(hit, _)| *hit == action).unwrap().1;
                    let (line, card) = (of(Action::Line(1)), of(Action::Comment));
                    assert!(card.y >= line.y + line.height || card.y + card.height <= line.y, "{about}");
                }
            }
        }
    }
}

#[test]
fn what_has_no_lines_is_said_in_words() {
    let mut ui = empty();
    let renamed = File { path: "src/new.rs".into(), from: Some("src/old.rs".into()), staged: false, status: 'R' };
    let patch = Patch { file: renamed.clone(), digest: [1; 32], text: "similarity index 100%\nrename from src/old.rs\nrename to src/new.rs\n".into() };
    let list = || Arc::new(List { root: String::new(), branch: String::new(), files: vec![renamed.clone()] });
    ui.take(want("src/new.rs"), false, Ok(Page { list: list(), shown: Some((renamed.clone(), Ok(Diff::read(patch).unwrap()))) }));
    let said = words(&mut ui);
    assert!(said.contains("change empty ") && said.contains(" Only its name or its place changed.\n"), "{said}");
    assert!(said.contains(" src/new.rs | was src/old.rs\n") && !said.contains("change next"), "{said}");
    let binary = review::in_words("This file has no lines to show.");
    ui.take(want("src/new.rs"), false, Ok(Page { list: list(), shown: Some((renamed.clone(), Err(binary))) }));
    assert!(words(&mut ui).contains(" This file has no lines to show.\n"));
    // Nothing is said before there is something to say.
    assert!(!words(&mut empty()).contains("change empty"));
    assert_eq!(ui.place(), None);
    let place = Place { from: From::Working, path: "src/new.rs".into(), staged: false };
    assert_ne!(place, Place::default());
}

#[test]
fn an_answer_for_the_file_before_does_not_bring_it_back() {
    let mut ui = sample();
    let again = Want::File("src/İş.rs".into(), Some(false));
    // Find went on to another file while this one was read again.
    ui.turn_to(Arc::new(diff("src/pane.rs", 5, FIRST)));
    ui.take(again.clone(), true, page("src/İş.rs", 2, LATER));
    assert_eq!(ui.file.as_ref().unwrap().path, "src/pane.rs");
    ui.take(again.clone(), true, Err(LOST));
    assert!(ui.diff.is_some() && ui.trouble.is_empty());
    // Asked for by a press it comes.
    ui.take(again, false, page("src/İş.rs", 2, LATER));
    assert_eq!(ui.file.as_ref().unwrap().path, "src/İş.rs");
}
