//! The list of projects does not come, or not whole.
use super::front::{Front, TEXT, REFUSED, Rule, list};
use super::*;

const WHY: &str = "The project folder is temporarily unavailable.";

fn refuses() -> Rule {
    Rule::Answers(list, REFUSED, WHY.into())
}

/// A project, and an App with something between it and its Core.
fn with_a_project(ms: &Moonship, rule: Rule) -> (Front, AppWindow) {
    let orbit = ms.dir.join("orbit");
    fs::create_dir(&orbit).unwrap();
    ms.ok(&["projects", "add", orbit.to_str().unwrap()]);
    let front = Front::new(ms, rule);
    let app = AppWindow::attend(&mut front.app(ms));
    (front, app)
}

/// Whether the list shows a project.
fn lists(view: &str, name: &str) -> bool {
    view.lines().any(|line| line.starts_with(&format!("heading local.{name} ")))
}

fn line<'a>(view: &'a str, kind: &str) -> Option<&'a str> {
    view.lines().find(|line| line.starts_with(kind))
}

#[test]
fn a_list_that_was_refused_once_comes_by_itself() {
    let ms = Moonship::new();
    let (front, mut app) = with_a_project(&ms, refuses());
    assert!(comes(|| front.met() == 1));
    front.is(Rule::Passes);
    assert!(comes(|| lists(&described_text(&mut app), "orbit")), "{}", described_text(&mut app));
}

#[test]
fn a_list_that_does_not_come_says_why_in_its_place_and_is_asked_for_until_it_does() {
    let ms = Moonship::new();
    let (front, mut app) = with_a_project(&ms, refuses());
    assert!(comes(|| line(&described_text(&mut app), "list-unread local ").is_some_and(|line| line.ends_with(WHY))), "{}", described_text(&mut app));
    // New work needs it: the press is answered with the same words.
    assert_eq!(app.ask("command 81"), "ok");
    assert!(comes(|| line(&described_text(&mut app), "opening ").is_some_and(|line| line.ends_with(WHY))), "{}", described_text(&mut app));
    assert_eq!(app.ask(ESCAPE), "ok");
    // The window has nothing else to show: it says so in its middle too, and
    // not that there is no project yet. A press there asks at once, which is
    // seen for as long as no answer is there.
    let view = described_text(&mut app);
    assert!(line(&view, "start-unread local ").is_some_and(|line| line.contains(WHY)) && !view.contains("button start-folder ") && !view.contains("button list-ask-again "), "{view}");
    let button_says = |app: &mut AppWindow, words: &str| comes(|| line(&described_text(app), "button start-ask-again ").is_some_and(|line| line.ends_with(words)));
    front.is(Rule::Holds(list));
    let met = front.met();
    let button = app.describe().center("button", "start-ask-again");
    app.click_at(button);
    assert!(button_says(&mut app, " Trying again…"), "{}", described_text(&mut app));
    assert!(comes(|| front.met() > met));
    front.is(refuses());
    assert!(button_says(&mut app, " Try Again"), "{}", described_text(&mut app));
    front.is(Rule::Passes);
    assert!(comes(|| lists(&described_text(&mut app), "orbit")), "{}", described_text(&mut app));
    let view = described_text(&mut app);
    assert!(!view.contains("list-unread") && !view.contains("ask-again") && !view.contains("start-unread"), "{view}");
}

#[test]
fn what_the_list_showed_stays_while_it_does_not_come_anew() {
    let ms = Moonship::new();
    let (front, mut app) = with_a_project(&ms, Rule::Passes);
    assert!(comes(|| lists(&described_text(&mut app), "orbit")));
    front.is(refuses());
    let atlas = ms.dir.join("atlas");
    fs::create_dir(&atlas).unwrap();
    ms.ok(&["projects", "add", atlas.to_str().unwrap()]);
    assert!(comes(|| line(&described_text(&mut app), "list-unread local ").is_some()), "{}", described_text(&mut app));
    assert!(lists(&described_text(&mut app), "orbit"), "{}", described_text(&mut app));
    front.is(Rule::Passes);
    assert!(comes(|| lists(&described_text(&mut app), "atlas")), "{}", described_text(&mut app));
    let view = described_text(&mut app);
    assert!(lists(&view, "orbit") && !view.contains("list-unread"), "{view}");
}

#[test]
fn a_row_that_cannot_be_read_costs_itself() {
    let ms = Moonship::new();
    let rows = r#"{"id":"a","project":"One","root":"/a","name":"One","folder":"/a","branch":"main","terminals":[]},{"id":"b"}"#;
    let (_front, mut app) = with_a_project(&ms, Rule::Answers(list, TEXT, format!(r#"{{"version":1,"agents":[],"workspaces":[{rows}]}}"#)));
    assert!(comes(|| lists(&described_text(&mut app), "One")), "{}", described_text(&mut app));
    let view = described_text(&mut app);
    assert!(!view.contains("list-unread") && !view.contains("Update Moonship"), "{view}");
}

#[test]
fn only_a_list_of_a_later_moonship_asks_for_an_update() {
    let ms = Moonship::new();
    let (front, mut app) = with_a_project(&ms, Rule::Answers(list, TEXT, r#"{"version":2,"workspaces":[]}"#.into()));
    let says = |app: &mut AppWindow, words: &str| comes(|| line(&described_text(app), "list-unread local ").is_some_and(|line| line.ends_with(words)));
    assert!(says(&mut app, "Update Moonship on this computer to see projects."), "{}", described_text(&mut app));
    front.is(Rule::Answers(list, TEXT, "{".into()));
    assert!(says(&mut app, "The list of projects could not be read."), "{}", described_text(&mut app));
}
