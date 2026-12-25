//! The list in the person's own order, and their groups: moved, named,
//! coloured and folded in the window, kept by the computer that has the
//! projects and the same in every other window.
use super::closing::{press_offer, toasts};
use super::*;

const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;

/// Projects of a computer's home, each with a Terminal, in this order.
fn projects(host: &Client, names: &[&str]) {
    for name in names {
        terminal_in(host, name, name);
    }
    host.ok(&["focus", "1"]);
}

fn window(host: &Client, names: &[&str]) -> App {
    projects(host, names);
    let mut app = shown(host, 800);
    stands(&mut app, "local", &names.join(" "));
    app
}

/// The window on a computer, this high.
fn shown(host: &Client, height: i32) -> App {
    sized(host, 1280, height)
}

/// The window once it has this size, which would end what is held if it
/// came later: the bar at its bottom is as wide and stands as low. And once
/// its projects were read: their rows stand there before that, as the
/// Terminals tell of them, and are not to be moved yet.
fn sized(host: &Client, width: i32, height: i32) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask(&format!("resize {width} {height}"));
    until(|| {
        let scene = app.scene();
        let foot = scene.lines().find_map(|line| line.strip_prefix("foot bar "));
        let [_, y, wide, high] = foot.map_or([0; 4], |foot| foot.split(' ').map(|n| n.parse().unwrap()).collect::<Vec<i32>>().try_into().unwrap());
        scene.contains("\npane 1 ") && scene.contains("\nprojects-ready\n") && (1..=3).any(|scale| [wide, y + high] == [scale * width, scale * height])
    });
    app.still();
    app
}

/// Waits until the projects of another computer were read, by the menu of
/// one of them.
fn known(app: &mut App, project: &str) {
    until(|| {
        app.menu_of(&format!("workspace {project}"));
        let moves = moves(app);
        send_key(app, ESCAPE, 0);
        !moves.is_empty()
    });
}

/// The headings of a computer's list and the workspaces under them, from the
/// top: a group's as `<Work blue open>`, a task's as `-Flaky`.
fn listed(app: &mut App, computer: &str) -> String {
    let scene = app.scene();
    let Some(line) = scene.lines().find_map(|line| line.trim_start_matches("ok ").strip_prefix(&format!("computer {computer} "))) else { return String::new() };
    // A computer's heading is 30 points high, a project's 32.
    let heading = (line.split(' ').nth(3).unwrap().parse::<i32>().unwrap() * 32 / 30).to_string();
    let row = |line: &str| {
        let words: Vec<_> = line.split(' ').collect();
        let name = words.get(1)?.strip_prefix(computer)?.strip_prefix('.')?;
        match *words.first()? {
            "list-group" => Some(format!("<{name} {}>", words[6..].join(" "))),
            "workspace" if words[5] == heading => Some(name.to_owned()),
            "workspace" => Some(format!("-{name}")),
            _ => None,
        }
    };
    scene.lines().filter_map(row).collect::<Vec<_>>().join(" ")
}

/// Waits until the list of a computer is that.
#[track_caller]
fn stands(app: &mut App, computer: &str, wanted: &str) {
    let deadline = patience();
    while listed(app, computer) != wanted {
        assert!(std::time::Instant::now() < deadline, "{:?} is not {wanted:?}: {}", listed(app, computer), app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The items of the menu open now that change where something stands, a
/// sub-menu by its title.
fn moves(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let items = scene.lines().filter(|line| line.starts_with("menu-row ")).filter_map(|line| line.find("Move ").map(|at| line[at..].split(" | ").next().unwrap().to_owned()));
    items.collect()
}

fn writes(app: &mut App, name: &str) {
    app.ask(&format!("commit {name}"));
    send_key(app, RETURN, 0);
}

#[test]
fn the_menus_put_projects_in_groups_and_in_order_and_every_window_has_it() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas", "Notes", "Lumen"]);
    let mut other = App::start(&host, &["app", "--control"]);
    stands(&mut other, "local", "Orbit Atlas Notes Lumen");
    // A step is offered where there is something to go past.
    for (name, wanted) in [("Orbit", &["Move to Group", "Move Down"][..]), ("Notes", &["Move to Group", "Move Up", "Move Down"]), ("Lumen", &["Move to Group", "Move Up"])] {
        app.menu_of(&format!("workspace local.{name}"));
        assert_eq!(moves(&mut app), wanted, "{name}: {}", app.scene());
        send_key(&mut app, ESCAPE, 0);
    }
    app.menu_of("workspace local.Notes");
    app.choose("Move Up");
    assert_eq!(listed(&mut app, "local"), "Orbit Notes Atlas Lumen");
    stands(&mut other, "local", "Orbit Notes Atlas Lumen");

    // A new group is named in its heading, and there is none of it anywhere
    // until it has its name.
    app.menu_of("workspace local.Atlas");
    app.choose("New Group…");
    assert_eq!(listed(&mut app, "local"), "Orbit Notes <New_Group blue open> Atlas Lumen");
    assert!(app.scene().lines().any(|line| line.starts_with("rename card ") && line.ends_with(" group local text New Group selected")), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    assert_eq!(listed(&mut app, "local"), "Orbit Notes Atlas Lumen");
    assert!(host.ok(&["projects", "list"]).contains(r#""groups":[]"#));
    app.menu_of("workspace local.Atlas");
    app.choose("New Group…");
    writes(&mut app, "Work");
    stands(&mut other, "local", "Orbit Notes <Work blue open> Atlas Lumen");
    assert_eq!(listed(&mut app, "local"), "Orbit Notes <Work blue open> Atlas Lumen");

    // Put in and out by the names of the groups: the one it is in is ticked.
    let menu = app.menu_of("workspace local.Orbit");
    assert_eq!(menu[menu.len() - 3..], ["Work", "No Group", "New Group…"].map(str::to_owned), "{menu:?}");
    app.choose("Work");
    stands(&mut other, "local", "Notes <Work blue open> Atlas Orbit Lumen");
    // In a group it moves among those of the group.
    app.menu_of("workspace local.Orbit");
    assert_eq!(moves(&mut app), ["Move to Group", "Move Up"]);
    app.choose("Move Up");
    stands(&mut other, "local", "Notes <Work blue open> Orbit Atlas Lumen");
    app.menu_of("workspace local.Atlas");
    app.choose("No Group");
    stands(&mut other, "local", "Notes <Work blue open> Orbit Atlas Lumen");
    until(|| !host.ok(&["projects", "list"]).contains("/Atlas\"]"));
    // One past the group goes past all of it, and never into it.
    app.menu_of("workspace local.Atlas");
    app.choose("Move Up");
    stands(&mut other, "local", "Notes Atlas <Work blue open> Orbit Lumen");

    // The group's own menu.
    let menu = app.menu_of("list-group local.Work");
    let colours = ["Blue", "Orange", "Purple", "Teal", "Red", "Green", "Pink", "Yellow", "None"];
    let own = ["Fold Group", "Move Up", "Move Down", "Rename Group…", "Take Group Apart"];
    assert_eq!(menu.iter().map(String::as_str).collect::<Vec<_>>(), [&own[..], &colours[..]].concat());
    app.choose("Green");
    stands(&mut other, "local", "Notes Atlas <Work green open> Orbit Lumen");
    app.menu_of("list-group local.Work");
    app.choose("Move Up");
    stands(&mut other, "local", "Notes <Work green open> Orbit Atlas Lumen");
    // The order and the groups are those the computer has.
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""name":"Work","color":"green","projects":["#), "{list}");
    app.menu_of("list-group local.Work");
    app.choose("Take Group Apart");
    stands(&mut other, "local", "Notes Orbit Atlas Lumen");
    // That is said, and Undo makes it again as it was, for every window.
    assert_eq!(toasts(&mut app), ["Took Work apart. Its projects stay where they are. | Undo"]);
    press_offer(&mut app);
    stands(&mut other, "local", "Notes <Work green open> Orbit Atlas Lumen");
    assert!(toasts(&mut app).is_empty());
    app.menu_of("list-group local.Work");
    app.choose("Take Group Apart");
    stands(&mut other, "local", "Notes Orbit Atlas Lumen");
    // A window opened later has it as well.
    drop(other);
    let mut later = App::start(&host, &["app", "--control"]);
    stands(&mut later, "local", "Notes Orbit Atlas Lumen");
}

#[test]
fn a_group_made_again_leaves_a_project_where_it_was_put_since() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas", "Notes"]);
    app.menu_of("workspace local.Orbit");
    app.choose("New Group…");
    writes(&mut app, "Work");
    app.menu_of("workspace local.Atlas");
    app.choose("Work");
    stands(&mut app, "local", "<Work blue open> Orbit Atlas Notes");
    app.menu_of("list-group local.Work");
    app.choose("Take Group Apart");
    until(|| !host.ok(&["projects", "list"]).contains(r#""name":"Work""#));
    let atlas = host.0.join("Atlas").canonicalize().unwrap();
    host.ok(&["projects", "groups", "new", "Trials", atlas.to_str().unwrap()]);
    stands(&mut app, "local", "Orbit <Trials blue open> Atlas Notes");
    press_offer(&mut app);
    stands(&mut app, "local", "<Work blue open> Orbit <Trials blue open> Atlas Notes");
}

#[test]
fn a_groups_name_is_written_in_its_heading_and_one_that_cannot_be_says_why_there() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas", "Notes"]);
    for (project, name) in [("Orbit", "Work"), ("Atlas", "Trials")] {
        app.menu_of(&format!("workspace local.{project}"));
        app.choose("New Group…");
        writes(&mut app, name);
    }
    stands(&mut app, "local", "<Work blue open> Orbit <Trials orange open> Atlas Notes");
    let wrong = |app: &mut App| app.scene().lines().find_map(|line| line.strip_prefix("rename wrong ")).map(str::to_owned);
    app.menu_of("list-group local.Trials");
    app.choose("Rename Group…");
    writes(&mut app, "work");
    assert_eq!(wrong(&mut app).as_deref(), Some("There is a group of that name."), "{}", app.scene());
    // What is written next is another name.
    app.ask("command 21");
    send_key(&mut app, 0x33, 0);
    assert_eq!(wrong(&mut app), None);
    send_key(&mut app, RETURN, 0);
    assert_eq!(wrong(&mut app).as_deref(), Some("A group needs a name."), "{}", app.scene());
    writes(&mut app, "Side work");
    stands(&mut app, "local", "<Work blue open> Orbit <Side_work orange open> Atlas Notes");
    assert!(!app.scene().contains("\nrename "), "{}", app.scene());

    // A press beside the field keeps the name, one that cannot be is told
    // of once.
    let [x, y, width, height] = app.place_of("list-group local.Side_work");
    let twice = format!("{} {}", x + width / 3, y + height / 2);
    for (clicks, kind) in [(1, "down"), (1, "up"), (2, "down"), (2, "up")] {
        app.ask(&format!("mouse {kind} 0 {twice} {clicks}"));
    }
    let field = app.place_of("rename card");
    assert!(field[0] > x + height && field[0] + field[2] <= x + width, "{field:?}");
    assert_eq!(listed(&mut app, "local"), "<Work blue open> Orbit <Side_work orange open> Atlas Notes", "the first click folded it");
    app.ask("commit WORK");
    app.click("workspace local.Notes");
    assert_eq!(wrong(&mut app).as_deref(), Some("There is a group of that name."));
    app.click("workspace local.Notes");
    assert!(!app.scene().contains("\nrename ") && page_of(&mut app).is_none(), "{}", app.scene());
    stands(&mut app, "local", "<Work blue open> Orbit <Side_work orange open> Atlas Notes");
    app.menu_of("list-group local.Side_work");
    app.choose("Rename Group…");
    app.ask("commit Trials");
    app.click("workspace local.Notes");
    stands(&mut app, "local", "<Work blue open> Orbit <Trials orange open> Atlas Notes");
}

#[test]
fn a_press_on_a_groups_heading_folds_it_here_alone_and_the_numbers_count_its_rows_all_the_same() {
    let host = Client::new();
    let asks = agent_in(&host, "Atlas", &[("working", "Reading", "Fix the list"), ("blocked:kind=question", "Which port?", "Fix the list")]);
    projects(&host, &["Orbit", "Notes"]);
    let mut app = shown(&host, 800);
    stands(&mut app, "local", "Atlas Orbit Notes");
    app.menu_of("workspace local.Atlas");
    app.choose("New Group…");
    writes(&mut app, "Work");
    app.menu_of("workspace local.Notes");
    app.choose("Work");
    stands(&mut app, "local", "<Work blue open> Atlas Notes Orbit");
    let mut other = App::start(&host, &["app", "--control"]);
    stands(&mut other, "local", "<Work blue open> Atlas Notes Orbit");
    app.click("list-group local.Work");
    stands(&mut app, "local", "<Work blue folded 1 working> Orbit");
    // ⌘3 is the third row still.
    app.ask("command 29");
    until(|| app.scene().contains("\npane 2 "));
    app.ask("command 28");
    until(|| app.scene().contains("\npane 3 "));
    // The one that asks stands in sight, under its project, and the sign
    // leads to it.
    host.ok(&["write", &asks, "\r"]);
    stands(&mut app, "local", "<Work blue folded 1 waiting> Atlas Orbit");
    assert!(app.scene().contains("\nagent local.1 "), "{}", app.scene());
    app.click("list-group-sign local.Work");
    see(&mut app, "\npane 1 ");
    assert_eq!(app.menu_of("list-group local.Work")[0], "Show Group");
    app.choose("Show Group");
    stands(&mut app, "local", "<Work blue open> Atlas Notes Orbit");
    assert_eq!(listed(&mut other, "local"), "<Work blue open> Atlas Notes Orbit");
}

/// Presses what is named and drags it with the button held to this far down
/// another's heading or row, 1 being its foot.
fn drag(app: &mut App, what: &str, to: &str, part: f64) -> (i32, i32) {
    let (x, y) = app.center_of(what);
    app.ask(&format!("mouse down 0 {x} {y}"));
    let [_, top, _, height] = app.place_of(to);
    let end = top + (f64::from(height) * part) as i32;
    for step in 1..=4 {
        app.ask(&format!("mouse drag 0 {x} {}", y + (end - y) * step / 4));
    }
    (x, end)
}

fn let_go(app: &mut App, (x, y): (i32, i32)) {
    app.ask(&format!("mouse up 0 {x} {y}"));
}

/// What of the list says where something lands.
fn landing(app: &mut App) -> Option<String> {
    app.scene().lines().find_map(|line| line.strip_prefix("list-line here ").map(|at| format!("line {at}")).or(line.strip_prefix("list-ring here ").map(|at| format!("ring {at}"))))
}

#[test]
fn a_project_dropped_on_the_middle_of_another_is_a_group_with_it_and_its_name_is_written_next() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas", "Notes", "Lumen"]);
    let mut other = App::start(&host, &["app", "--control"]);
    stands(&mut other, "local", "Orbit Atlas Notes Lumen");
    let end = drag(&mut app, "workspace local.Lumen", "workspace local.Atlas", 0.5);
    let [x, y, width, height] = app.place_of("workspace local.Atlas");
    assert_eq!(landing(&mut app), Some(format!("ring {x} {y} {width} {height}")));
    assert!(app.scene().lines().any(|line| line.starts_with("list-drag project ") && line.ends_with(" local")), "{}", app.scene());
    let_go(&mut app, end);
    assert_eq!(listed(&mut app, "local"), "Orbit <New_Group blue open> Atlas Lumen Notes");
    assert!(app.scene().lines().any(|line| line.starts_with("rename card ") && line.ends_with(" group local text New Group selected")), "{}", app.scene());
    assert!(!app.scene().contains("\nlist-drag ") && landing(&mut app).is_none() && page_of(&mut app).is_none());
    writes(&mut app, "Side work");
    stands(&mut other, "local", "Orbit <Side_work blue open> Atlas Lumen Notes");
    // Esc leaves the next one with the name it came with.
    let end = drag(&mut app, "workspace local.Notes", "workspace local.Orbit", 0.5);
    let_go(&mut app, end);
    send_key(&mut app, ESCAPE, 0);
    stands(&mut other, "local", "<New_Group orange open> Orbit Notes <Side_work blue open> Atlas Lumen");
    assert!(!app.scene().contains("\nrename "), "{}", app.scene());
}

#[test]
fn what_is_dragged_goes_where_the_line_is_once_and_esc_leaves_it_where_it_was() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas", "Notes", "Lumen"]);
    let line = |app: &mut App| landing(app).filter(|says| says.starts_with("line "));
    // Between two, over the first and after the last.
    let end = drag(&mut app, "workspace local.Lumen", "workspace local.Atlas", 0.1);
    assert!(line(&mut app).is_some_and(|says| !says.ends_with(" inside")), "{}", app.scene());
    let_go(&mut app, end);
    stands(&mut app, "local", "Orbit Lumen Atlas Notes");
    let end = drag(&mut app, "workspace local.Orbit", "workspace local.Notes", 4.);
    let_go(&mut app, end);
    stands(&mut app, "local", "Lumen Atlas Notes Orbit");
    until(|| host.ok(&["projects", "list"]).find("/Lumen\"").unwrap_or(usize::MAX) < host.ok(&["projects", "list"]).find("/Atlas\"").unwrap_or(0));
    // Nothing of it was a press.
    assert!(page_of(&mut app).is_none(), "{}", app.scene());
    // Esc gives up, and letting go does nothing any more.
    let end = drag(&mut app, "workspace local.Orbit", "workspace local.Lumen", 0.1);
    assert!(line(&mut app).is_some());
    send_key(&mut app, ESCAPE, 0);
    assert!(!app.scene().contains("\nlist-drag ") && line(&mut app).is_none(), "{}", app.scene());
    let_go(&mut app, end);
    assert!(page_of(&mut app).is_none());
    assert_eq!(listed(&mut app, "local"), "Lumen Atlas Notes Orbit");
    // Beside the list, and where it stands, it goes nowhere.
    let (_, y) = drag(&mut app, "workspace local.Orbit", "workspace local.Lumen", 0.1);
    app.ask(&format!("mouse drag 0 900 {y}"));
    assert!(app.scene().contains("\nlist-drag ") && line(&mut app).is_none(), "{}", app.scene());
    let_go(&mut app, (900, y));
    // Nor where it came back to its own place, which is no press either.
    drag(&mut app, "workspace local.Orbit", "workspace local.Lumen", 0.1);
    let own = app.center_of("workspace local.Orbit");
    app.ask(&format!("mouse drag 0 {} {}", own.0, own.1));
    assert!(app.scene().contains("\nlist-drag ") && line(&mut app).is_none(), "{}", app.scene());
    let_go(&mut app, own);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(page_of(&mut app).is_none(), "{}", app.scene());
    // A press that is let go of where it was is one, and once.
    assert_eq!(listed(&mut app, "local"), "Lumen Atlas Notes Orbit");
    app.click("workspace local.Atlas");
    until(|| page_of(&mut app).as_deref() == Some("Atlas"));
    // The page has Esc to go away with: not while something is dragged.
    drag(&mut app, "workspace local.Orbit", "workspace local.Lumen", 0.1);
    send_key(&mut app, ESCAPE, 0);
    assert!(!app.scene().contains("\nlist-drag ") && page_of(&mut app).as_deref() == Some("Atlas"), "{}", app.scene());
}

#[test]
fn what_is_held_is_let_go_of_once_it_is_gone_from_the_list() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas"]);
    let comet = host.0.join("Comet");
    std::fs::create_dir_all(&comet).unwrap();
    host.ok(&["projects", "add", comet.to_str().unwrap()]);
    stands(&mut app, "local", "Orbit Atlas Comet");
    // What goes from the list elsewhere leaves nothing on the pointer. What
    // is still in it stays there, however the list is told anew.
    drag(&mut app, "workspace local.Orbit", "workspace local.Atlas", 0.9);
    host.ok(&["projects", "remove", comet.to_str().unwrap()]);
    stands(&mut app, "local", "Orbit Atlas");
    assert!(app.scene().contains("\nlist-drag project ") && landing(&mut app).is_some(), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    host.ok(&["projects", "add", comet.to_str().unwrap()]);
    stands(&mut app, "local", "Orbit Atlas Comet");
    let end = drag(&mut app, "workspace local.Comet", "workspace local.Orbit", 0.1);
    assert!(app.scene().contains("\nlist-drag project ") && landing(&mut app).is_some(), "{}", app.scene());
    host.ok(&["projects", "remove", comet.to_str().unwrap()]);
    stands(&mut app, "local", "Orbit Atlas");
    until(|| !app.scene().contains("\nlist-drag "));
    let_go(&mut app, end);
    assert_eq!(listed(&mut app, "local"), "Orbit Atlas");
    assert!(page_of(&mut app).is_none(), "{}", app.scene());
}

#[test]
fn a_project_is_dragged_into_a_group_and_out_of_it_and_the_group_with_all_of_it() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas", "Notes", "Lumen"]);
    app.menu_of("workspace local.Atlas");
    app.choose("New Group…");
    writes(&mut app, "Work");
    stands(&mut app, "local", "Orbit <Work blue open> Atlas Notes Lumen");
    let mut drop = |what: &str, to: &str, part: f64, says: &str, wanted: &str| {
        let end = drag(&mut app, what, to, part);
        let shows = landing(&mut app).unwrap_or_default();
        let kind = format!("{}{}", shows.split(' ').next().unwrap(), if shows.ends_with(" inside") { " inside" } else { "" });
        assert_eq!(kind, says, "{what} on {to}: {}", app.scene());
        let_go(&mut app, end);
        stands(&mut app, "local", wanted);
    };
    // On its heading it is the last of it, right under that the first.
    drop("workspace local.Lumen", "list-group local.Work", 0.5, "ring", "Orbit <Work blue open> Atlas Lumen Notes");
    drop("workspace local.Notes", "list-group local.Work", 0.9, "line inside", "Orbit <Work blue open> Notes Atlas Lumen");
    drop("workspace local.Lumen", "workspace local.Notes", 0.2, "line inside", "Orbit <Work blue open> Lumen Notes Atlas");
    drop("workspace local.Notes", "list-group local.Work", 0.1, "line", "Orbit Notes <Work blue open> Lumen Atlas");
    // A group goes past what stands by itself.
    drop("list-group local.Work", "workspace local.Orbit", 0.2, "line", "<Work blue open> Lumen Atlas Orbit Notes");
    drop("list-group local.Work", "workspace local.Orbit", 0.9, "line", "Orbit <Work blue open> Lumen Atlas Notes");
    // With its last project out of it, it goes.
    drop("workspace local.Lumen", "workspace local.Orbit", 0.1, "line", "Lumen Orbit <Work blue open> Atlas Notes");
    drop("workspace local.Atlas", "workspace local.Notes", 0.9, "line", "Lumen Orbit Notes Atlas");
    until(|| host.ok(&["projects", "list"]).contains(r#""groups":[]"#));
}

#[test]
fn a_workspace_is_dragged_among_those_of_its_project_and_no_further() {
    let host = Client::new();
    projects(&host, &["Orbit", "Atlas"]);
    let orbit = first_workspace(&host.ok(&["projects", "list"])).to_owned();
    for name in ["Search", "Draw", "Export"] {
        host.ok(&["projects", "share", &orbit, name]);
    }
    let mut app = shown(&host, 800);
    stands(&mut app, "local", "Orbit -Search -Draw -Export Atlas");
    let end = drag(&mut app, "workspace local.Export", "workspace local.Search", 0.3);
    let_go(&mut app, end);
    stands(&mut app, "local", "Orbit -Export -Search -Draw Atlas");
    // Another project is no place for it.
    let end = drag(&mut app, "workspace local.Export", "workspace local.Atlas", 0.9);
    assert!(app.scene().contains("\nlist-drag workspace ") && landing(&mut app).is_none(), "{}", app.scene());
    let_go(&mut app, end);
    let end = drag(&mut app, "workspace local.Export", "workspace local.Draw", 0.9);
    let_go(&mut app, end);
    stands(&mut app, "local", "Orbit -Search -Draw -Export Atlas");
    // Its menu does the same by one, and leads into no group.
    for (name, wanted) in [("Search", &["Move Down"][..]), ("Draw", &["Move Up", "Move Down"]), ("Export", &["Move Up"])] {
        app.menu_of(&format!("workspace local.{name}"));
        assert_eq!(moves(&mut app), wanted, "{name}: {}", app.scene());
        send_key(&mut app, ESCAPE, 0);
    }
    app.menu_of("workspace local.Export");
    app.choose("Move Up");
    stands(&mut app, "local", "Orbit -Search -Export -Draw Atlas");
    until(|| {
        let list = host.ok(&["projects", "list"]);
        list.find(r#""name":"Export""#).unwrap() < list.find(r#""name":"Draw""#).unwrap()
    });
}

/// The agents of a computer's list, from the top.
fn agents(app: &mut App, computer: &str) -> String {
    let start = format!("agent {computer}.");
    app.scene().lines().filter_map(|line| line.strip_prefix(&start)?.split(' ').next().map(str::to_owned)).collect::<Vec<_>>().join(" ")
}

/// These of a computer's tabs, in their order.
fn tabs(host: &Client, ids: &[&String]) -> String {
    let there = host.ok(&["layout"]);
    let tabs = there.lines().filter_map(|line| line.strip_prefix("tab "));
    tabs.filter(|tab| ids.iter().any(|id| id == tab)).collect::<Vec<_>>().join(" ")
}

/// Three agents of a project's folder, once their rows are there.
fn three(app: &mut App, host: &Client, computer: &str) -> [String; 3] {
    install_in(host, ".local/bin/codex", super::handing::AGENT);
    let ids = ["First", "Second", "Third"].map(|name| super::handing::agent_in(host, &host.0.join("Orbit"), name, "idle"));
    until(|| agents(app, computer) == ids.join(" "));
    app.still();
    ids
}

#[test]
fn an_agent_is_dragged_among_those_of_its_folder_and_its_tab_goes_along() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas"]);
    let mut other = shown(&host, 800);
    let [one, two, three] = three(&mut app, &host, "local");
    let row = |id: &str| format!("agent local.{id}");
    let end = drag(&mut app, &row(&three), &row(&one), 0.2);
    assert!(app.scene().contains("\nlist-drag agent ") && landing(&mut app).is_some_and(|says| says.starts_with("line ")), "{}", app.scene());
    let front = app.scene().lines().find(|line| line.starts_with("pane ")).map(str::to_owned);
    let_go(&mut app, end);
    // It stands there at once, here and in every other window, and it was no
    // press: what was in front still is.
    assert_eq!(agents(&mut app, "local"), format!("{three} {one} {two}"));
    until(|| agents(&mut other, "local") == format!("{three} {one} {two}"));
    assert_eq!(app.scene().lines().find(|line| line.starts_with("pane ")).map(str::to_owned), front);
    let tabs = |host: &Client| tabs(host, &[&one, &two, &three]);
    until(|| tabs(&host) == format!("{three} {one} {two}"));
    // Another project is no place for it, and Esc leaves it where it was.
    let end = drag(&mut app, &row(&three), "workspace local.Atlas", 0.8);
    assert!(app.scene().contains("\nlist-drag agent ") && landing(&mut app).is_none(), "{}", app.scene());
    let_go(&mut app, end);
    let end = drag(&mut app, &row(&three), &row(&two), 0.8);
    assert!(landing(&mut app).is_some());
    send_key(&mut app, ESCAPE, 0);
    let_go(&mut app, end);
    assert_eq!(agents(&mut app, "local"), format!("{three} {one} {two}"));
    // Under the last of them it is the last.
    let end = drag(&mut app, &row(&three), &row(&two), 0.8);
    let_go(&mut app, end);
    until(|| tabs(&host) == format!("{one} {two} {three}"));
    assert_eq!(agents(&mut app, "local"), format!("{one} {two} {three}"));
    // A press on it opens it as before.
    app.click(&row(&one));
    see(&mut app, &format!("\npane {one} "));
}

#[test]
fn an_agent_of_another_computer_is_dragged_there_and_stays_there() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        projects(host, &["Orbit"]);
    }
    let mut app = shown(&pair.here, 900);
    stands(&mut app, "studio", "Orbit");
    known(&mut app, "studio.Orbit");
    let [one, two, three] = three(&mut app, &pair.there, "studio");
    let row = |id: &str| format!("agent studio.{id}");
    let end = drag(&mut app, &row(&one), &row(&three), 0.8);
    let_go(&mut app, end);
    let wanted = format!("{two} {three} {one}");
    assert_eq!(agents(&mut app, "studio"), wanted);
    until(|| tabs(&pair.there, &[&one, &two, &three]) == wanted);
    app.still();
    assert_eq!(agents(&mut app, "studio"), wanted);
}

#[test]
fn with_less_than_all_shown_nothing_is_dragged_and_no_step_is_offered() {
    let host = Client::new();
    agent_in(&host, "Atlas", &[("working", "Reading", "Fix the list"), ("blocked:kind=question", "Which port?", "Fix the list")]);
    agent_in(&host, "Notes", &[("working", "Reading", "Fix the page"), ("blocked:kind=question", "Which port?", "Fix the page")]);
    projects(&host, &["Orbit"]);
    let mut app = shown(&host, 800);
    stands(&mut app, "local", "Atlas Notes Orbit");
    app.click("button list-filter");
    app.choose("Working");
    stands(&mut app, "local", "Atlas Notes");
    let end = drag(&mut app, "workspace local.Notes", "workspace local.Atlas", 0.1);
    assert!(!app.scene().contains("\nlist-drag "), "{}", app.scene());
    let_go(&mut app, end);
    app.menu_of("workspace local.Notes");
    assert_eq!(moves(&mut app), ["Move to Group"]);
    send_key(&mut app, ESCAPE, 0);
    app.click("button list-filter");
    app.choose("All");
    stands(&mut app, "local", "Atlas Notes Orbit");
    app.menu_of("workspace local.Notes");
    assert_eq!(moves(&mut app), ["Move to Group", "Move Up", "Move Down"]);
}

#[test]
fn another_computers_projects_are_moved_there_and_one_that_goes_in_the_middle_of_it_says_so() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        projects(host, &["Orbit", "Atlas", "Notes"]);
    }
    let mut app = shown(&pair.here, 900);
    for computer in ["local", "studio"] {
        stands(&mut app, computer, "Orbit Atlas Notes");
    }
    known(&mut app, "studio.Orbit");
    let end = drag(&mut app, "workspace studio.Notes", "workspace studio.Orbit", 0.1);
    assert!(landing(&mut app).is_some(), "{}", app.scene());
    let_go(&mut app, end);
    stands(&mut app, "studio", "Notes Orbit Atlas");
    app.menu_of("workspace studio.Atlas");
    app.choose("New Group…");
    writes(&mut app, "Work");
    until(|| pair.there.ok(&["projects", "list"]).contains(r#""name":"Work""#));
    stands(&mut app, "studio", "Notes Orbit <Work blue open> Atlas");
    assert_eq!(listed(&mut app, "local"), "Orbit Atlas Notes");
    assert!(pair.here.ok(&["projects", "list"]).contains(r#""groups":[]"#));
    // One computer's project is dropped nowhere in another's list.
    let end = drag(&mut app, "workspace local.Atlas", "workspace studio.Orbit", 0.5);
    assert!(app.scene().contains("\nlist-drag project ") && landing(&mut app).is_none(), "{}", app.scene());
    let_go(&mut app, end);
    assert_eq!(listed(&mut app, "studio"), "Notes Orbit <Work blue open> Atlas");

    // The computer goes while one of its projects is held over another.
    let end = drag(&mut app, "workspace studio.Orbit", "workspace studio.Notes", 0.1);
    assert!(landing(&mut app).is_some());
    pair.run(&["bridge", "disconnect", "studio"]);
    see(&mut app, " studio is not connected. Nothing was moved.\n");
    assert!(!app.scene().contains("\nlist-drag ") && landing(&mut app).is_none(), "{}", app.scene());
    let_go(&mut app, end);
    assert!(page_of(&mut app).is_none());
    assert!(pair.there.ok(&["projects", "list"]).contains(r#""name":"Work""#));
}

#[test]
fn a_computer_of_before_keeps_no_order_and_a_press_says_what_would_give_it_one() {
    let pair = Pair::earlier("0.37");
    projects(&pair.here, &["Orbit"]);
    projects(&pair.there, &["Orbit", "Atlas"]);
    let mut app = shown(&pair.here, 800);
    stands(&mut app, "studio", "Orbit Atlas");
    known(&mut app, "studio.Orbit");
    let end = drag(&mut app, "workspace studio.Atlas", "workspace studio.Orbit", 0.1);
    assert!(!app.scene().contains("\nlist-drag "), "{}", app.scene());
    let_go(&mut app, end);
    for item in ["Move Down", "New Group…"] {
        app.menu_of("workspace studio.Orbit");
        app.choose(item);
        see(&mut app, " Update Moonship on studio to arrange its projects.\n");
        assert!(!app.scene().contains("\nrename "), "{}", app.scene());
        app.menu_of("workspace local.Orbit");
        send_key(&mut app, ESCAPE, 0);
    }
    assert_eq!(listed(&mut app, "studio"), "Orbit Atlas");
}

#[test]
fn a_project_pinned_is_on_top_in_every_window_and_what_is_dragged_stops_under_it() {
    let host = Client::new();
    let mut app = window(&host, &["Orbit", "Atlas", "Notes", "Lumen"]);
    let mut other = App::start(&host, &["app", "--control"]);
    stands(&mut other, "local", "Orbit Atlas Notes Lumen");
    app.menu_of("workspace local.Notes");
    app.choose("Pin to Top");
    for app in [&mut app, &mut other] {
        stands(app, "local", "Notes Orbit Atlas Lumen");
    }
    let end = drag(&mut other, "workspace local.Lumen", "workspace local.Notes", 0.1);
    let_go(&mut other, end);
    for app in [&mut app, &mut other] {
        stands(app, "local", "Notes Lumen Orbit Atlas");
    }
    // It comes back to where it stood among the rest.
    app.menu_of("workspace local.Notes");
    app.choose("Unpin");
    stands(&mut other, "local", "Lumen Orbit Atlas Notes");
}

#[test]
fn the_keys_move_what_the_lit_row_is_of_by_one() {
    let host = Client::new();
    projects(&host, &["Orbit", "Atlas", "Notes"]);
    let orbit = first_workspace(&host.ok(&["projects", "list"])).to_owned();
    for name in ["Search", "Draw"] {
        host.ok(&["projects", "share", &orbit, name]);
    }
    let mut app = shown(&host, 800);
    stands(&mut app, "local", "Orbit -Search -Draw Atlas Notes");
    let (up, down) = ("command 307", "command 308");
    // At its end it stays.
    for (key, wanted) in [(down, "Atlas Orbit -Search -Draw Notes"), (down, "Atlas Notes Orbit -Search -Draw"), (down, "Atlas Notes Orbit -Search -Draw"), (up, "Atlas Orbit -Search -Draw Notes")] {
        app.ask(key);
        stands(&mut app, "local", wanted);
    }
    until(|| {
        let list = host.ok(&["projects", "list"]);
        list.find("/Atlas\"").unwrap() < list.find("/Orbit\"").unwrap()
    });
    // A workspace of the project, once its row is the lit one.
    app.click("workspace local.Draw");
    until(|| app.row("local.Draw").is_some_and(|row| row.front));
    app.ask(up);
    stands(&mut app, "local", "Atlas Orbit -Draw -Search Notes");
    app.ask(up);
    assert_eq!(listed(&mut app, "local"), "Atlas Orbit -Draw -Search Notes");
}

#[test]
fn in_a_narrow_window_it_is_dragged_in_the_list_over_the_work() {
    let host = Client::new();
    projects(&host, &["Orbit", "Atlas", "Notes"]);
    let mut app = sized(&host, 460, 560);
    assert!(!app.scene().contains("\nworkspace "), "{}", app.scene());
    app.click("button sidebar");
    stands(&mut app, "local", "Orbit Atlas Notes");
    let end = drag(&mut app, "workspace local.Notes", "workspace local.Orbit", 0.1);
    assert!(landing(&mut app).is_some(), "{}", app.scene());
    let_go(&mut app, end);
    stands(&mut app, "local", "Notes Orbit Atlas");
    // Esc puts back what is dragged and leaves the list where it is.
    drag(&mut app, "workspace local.Notes", "workspace local.Atlas", 0.5);
    assert!(landing(&mut app).is_some(), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    assert!(landing(&mut app).is_none(), "{}", app.scene());
    assert_eq!(listed(&mut app, "local"), "Notes Orbit Atlas");
}

#[test]
fn the_list_scrolls_on_under_what_is_held_at_its_end() {
    let host = Client::new();
    let names: Vec<String> = (1..=14).map(|n| format!("Project{n:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    projects(&host, &names);
    let mut app = shown(&host, 480);
    until(|| app.row("local.Project14").is_some());
    let foot = app.place_of("button settings")[1];
    let start = app.place_of("workspace local.Project14")[1];
    assert!(start > foot, "the list goes on nowhere");
    let (x, y) = app.center_of("workspace local.Project02");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse drag 0 {x} {}", y + 40));
    app.ask(&format!("mouse drag 0 {x} {}", foot + 10));
    // With the pointer at rest it goes on by itself, as far as it goes.
    let mut before = start;
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let now = app.place_of("workspace local.Project14")[1];
        now < foot && now == std::mem::replace(&mut before, now)
    });
    assert!(landing(&mut app).is_some_and(|says| says.starts_with("line ")), "{}", app.scene());
    app.ask(&format!("mouse up 0 {x} {}", foot + 10));
    let last = |app: &mut App| listed(app, "local").split(' ').next_back().unwrap().to_owned();
    until(|| last(&mut app) == "Project02");
    until(|| {
        let list = host.ok(&["projects", "list"]);
        list.find("/Project14\"").unwrap() < list.find("/Project02\"").unwrap()
    });
}
