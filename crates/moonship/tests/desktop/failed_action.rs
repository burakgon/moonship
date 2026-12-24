//! The bar under the output of an action that failed: Ask an Agent to Fix
//! It, and Run Again.
use super::*;

/// The rectangle a line of the scene that starts with `prefix` names.
#[track_caller]
fn rect_of(scene: &str, prefix: &str) -> [i32; 4] {
    let line = scene.lines().find_map(|line| line.strip_prefix(prefix)).unwrap_or_else(|| panic!("no {prefix:?} in\n{scene}"));
    let mut numbers = line.split(' ').map(|n| n.parse().unwrap_or_else(|_| panic!("{line}")));
    std::array::from_fn(|_| numbers.next().unwrap())
}

/// The middle of what a line of the scene names.
#[track_caller]
fn middle(app: &mut App, name: &str) -> (i32, i32) {
    app.still();
    let [x, y, wide, high] = rect_of(&app.scene(), &format!("{name} "));
    (x + wide / 2, y + high / 2)
}

/// Orbit with an action, Test, that has just failed: its Terminal in front,
/// the bar under what it printed.
fn failed(host: &Client) -> App {
    github_fixture(host);
    let folder = host.0.join("Orbit");
    std::fs::write(folder.join("fail.sh"), "echo run >> runs.txt\necho 'Tests  1 failed | 12 passed (13)'\nexit 3\n").unwrap();
    host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Test", "sh fail.sh"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1500 800");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app.ask("command 210");
    until(|| app.scene().lines().any(|line| line.starts_with("failure-bar ") && line.ends_with(" Test failed 1 of 13 exit 3")));
    app
}

/// How often it ran.
fn runs(host: &Client) -> usize {
    std::fs::read_to_string(host.0.join("Orbit").join("runs.txt")).unwrap_or_default().lines().count()
}

/// Words chosen in the output and let go over the bar choose words: they
/// do not run the action again, which would take the output away. A press
/// that began on Run Again and is let go beside it does nothing either.
#[test]
fn an_action_runs_again_by_a_press_on_its_button_and_not_by_words_chosen_down_to_it() {
    let host = Client::new();
    let mut app = failed(&host);
    let (x, y) = middle(&mut app, "failure-button again");
    let [left, top, ..] = rect_of(&app.scene(), "failure-bar ");
    app.at_once(&[format!("mouse down 0 {} {}", left + 40, top - 300), format!("mouse drag 0 {} {}", x - 40, top - 40), format!("mouse drag 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
    app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse drag 0 {x} {}", top - 40), format!("mouse up 0 {x} {}", top - 40)]);
    app.still();
    assert_eq!(runs(&host), 1);
    assert!(app.scene().contains("\nfailure-bar "), "{}", app.scene());
    app.click("failure-button again");
    until(|| runs(&host) == 2);
}

/// A notice stands over the bar, whose buttons can be pressed all the while.
#[test]
fn a_notice_does_not_lie_on_the_bar() {
    let host = Client::new();
    let mut app = failed(&host);
    let editor = super::closing::shell(&host, "Editor");
    host.ok(&["focus", "2"]);
    app.ask("resize 1000 700");
    see(&mut app, &format!("\nbutton {editor}.close "));
    see(&mut app, "\nfailure-bar ");
    app.click(&format!("button {editor}.close"));
    see(&mut app, "\ntoast 0 ");
    let (notice, bar) = (app.place_of("toast 0"), app.place_of("failure-bar"));
    assert!(notice[1] + notice[3] < bar[1], "{notice:?} {bar:?}");
    app.click("failure-button again");
    until(|| runs(&host) == 2);
}

/// A page over the Terminal has the presses where the bar is under it.
#[test]
fn a_press_on_a_page_over_the_bar_runs_nothing_again() {
    let host = Client::new();
    let mut app = failed(&host);
    let (x, y) = middle(&mut app, "failure-button again");
    for page in ["command 121", "command 400", "command 81"] {
        app.ask(page);
        app.still();
        app.ask(&format!("mouse move 0 {x} {y}"));
        app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
        app.still();
        assert_eq!(runs(&host), 1, "{page}: {}", app.scene());
    }
}

/// The list of a narrow window lies over the bar, as over all of the
/// Terminal: the bar was drawn over the list's foot, and hid its Settings.
#[test]
fn the_list_of_a_narrow_window_lies_over_the_bar() {
    let host = Client::new();
    let mut app = failed(&host);
    app.ask("resize 470 700");
    until(|| app.scene().contains("\nfailure-bar "));
    app.still();
    let [x, y, _, high] = rect_of(&app.scene(), "failure-bar ");
    let ground = |app: &mut App| {
        let frame = host.0.join("frame.png");
        app.ask(&format!("frame {}", frame.display()));
        let (wide, _, rgba) = ::desktop::png::read(&frame).unwrap();
        // A point of the bar's line at its top, and one of what is over it.
        [y, y - high].map(|y| (y as usize * wide + x as usize + 4) * 4).map(|at| [rgba[at], rgba[at + 1], rgba[at + 2]])
    };
    let [line, over] = ground(&mut app);
    assert_ne!(line, over);
    app.ask("toggle-sidebar");
    until(|| app.scene().contains("\nbutton settings "));
    let [line, over] = ground(&mut app);
    assert_eq!(line, over, "the bar is drawn over the list");
    app.click("button settings");
    see(&mut app, "\nsetting card ");
    assert_eq!(runs(&host), 1);
}

/// An action that fails at once is over before the window can type to it:
/// the window waits for nothing then. It said "Opening Test…" over the bar
/// for a quarter of a minute, and after that that it had timed out.
#[test]
fn an_action_that_fails_at_once_is_not_still_being_opened() {
    let host = Client::new();
    let mut app = failed(&host);
    until(|| !app.scene().contains("\nopening "));
}

/// A new run of an action comes in front in place of the one before it:
/// after Run Again, whose tab goes only then, and after Restart, which ends
/// the run first. The tab beside it was in front, the new run behind it.
#[test]
fn a_new_run_of_an_action_comes_in_front_in_place_of_the_one_before_it() {
    let host = Client::new();
    let mut app = failed(&host);
    let ran = |app: &mut App, times: usize| {
        until(|| runs(&host) == times);
        until(|| {
            let scene = app.scene();
            let tabs: Vec<&str> = scene.lines().filter(|line| line.starts_with("tab ") && line.ends_with(" Test")).collect();
            matches!(tabs[..], [tab] if tab.contains(" front ")) && !scene.contains("\nopening ")
        });
    };
    app.click("failure-button again");
    ran(&mut app, 2);
    std::fs::write(host.0.join("Orbit/fail.sh"), "echo run >> runs.txt\nexec cat\n").unwrap();
    app.click("failure-button again");
    ran(&mut app, 3);
    app.ask("command 210");
    until(|| app.menu().iter().any(|item| item.contains("Restart Test")));
    app.choose("Restart Test");
    ran(&mut app, 4);
}
