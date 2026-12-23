//! A card opened from Settings stands over it and gives it back as it was:
//! the actions sheet of a project, opened from Settings › Projects. Opened
//! from the window, the sheet is what it was.
use super::*;

const ESCAPE: u16 = 0x35;

/// The rectangle a line of the scene that starts with `prefix` names.
#[track_caller]
fn rect_of(scene: &str, prefix: &str) -> [i32; 4] {
    let line = scene.lines().find_map(|line| line.strip_prefix(prefix)).unwrap_or_else(|| panic!("no {prefix:?} in\n{scene}"));
    let mut numbers = line.split(' ').map(|n| n.parse().unwrap_or_else(|_| panic!("{line}")));
    std::array::from_fn(|_| numbers.next().unwrap())
}

/// Orbit with an action of its own, Dev, its Terminal in front, and the
/// window once it knows the computer's projects.
fn orbit(host: &Client) -> App {
    github_fixture(host);
    let folder = host.0.join("Orbit");
    host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Dev", "pnpm dev", "--icon", "play"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1736 1100");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app
}

/// Settings › Projects, on Orbit's Actions tab: where Add Action stands
/// then.
#[track_caller]
fn at_orbits_actions(app: &mut App) -> [i32; 4] {
    app.ask("settings projects");
    see(app, "\nprojects-row Orbit ");
    app.click("projects-row Orbit");
    // Its tabs under its head; New Work shows first, Actions once chosen.
    see(app, "\nprojects-part actions ");
    assert!(app.scene().lines().any(|line| line.starts_with("projects-part new-work ") && line.contains(" chosen")), "{}", app.scene());
    app.click("projects-part actions");
    until(|| app.scene().lines().any(|line| line.starts_with("button projects-add-action ") && !line.contains(" hidden")));
    assert!(app.scene().lines().any(|line| line.starts_with("projects-part actions ") && line.contains(" chosen")), "{}", app.scene());
    rect_of(&app.scene(), "button projects-add-action ")
}

/// What is typed in Settings' search.
fn searched(app: &mut App) -> String {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("setting search ")).unwrap_or_else(|| panic!("{scene}"));
    let words = line.splitn(5, ' ').nth(4).unwrap_or_default();
    words.strip_prefix("focus").unwrap_or(words).trim_start().to_owned()
}

/// A project can have more actions, and its files propose more, than the
/// sheet has room for: its list is scrolled, no row stands out of it, and
/// what is chosen comes into sight.
#[test]
fn the_sheets_list_is_scrolled_to_every_action_and_to_all_that_was_found() {
    let host = Client::new();
    github_fixture(&host);
    let folder = host.0.join("Orbit");
    for n in 1..=13 {
        host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", &format!("Step {n}"), &format!("echo {n}")]);
    }
    let scripts: Vec<String> = (1..=20).map(|n| format!(r#""task:{n}": "node task-{n}.js""#)).collect();
    std::fs::write(folder.join("package.json"), format!(r#"{{"name":"orbit","scripts":{{{}}}}}"#, scripts.join(","))).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1736 1100");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app.ask("command 212");
    see(&mut app, "\nactions-row step-1 ");
    let inside = |app: &mut App| {
        let scene = app.scene();
        let sheet = rect_of(&scene, "actions-page sheet ");
        let rows: Vec<&str> = scene.lines().filter(|line| ["actions-row ", "actions-proposal ", "actions-button new "].iter().any(|start| line.starts_with(start))).collect();
        assert!(!rows.is_empty(), "{scene}");
        for row in rows {
            let [_, y, _, height] = rect_of(&scene, &row.split(' ').take(2).map(|word| format!("{word} ")).collect::<String>());
            assert!(y >= sheet[1] && y + height <= sheet[1] + sheet[3], "{row} is out of the sheet {sheet:?}");
        }
    };
    inside(&mut app);
    // Down to the last thing found, which is ticked and kept: it is among
    // the actions then, and in sight as the one chosen.
    let (x, y) = app.center_of("actions-row step-5");
    app.ask(&format!("wheel {x} {y} -400"));
    see(&mut app, "\nactions-proposal task-20 ");
    inside(&mut app);
    app.click("actions-tick task-20");
    see(&mut app, "\nactions-button keep-1-ticked ");
    // The row above it, whose tick comes to nothing under the button.
    inside(&mut app);
    app.click("actions-button keep-1-ticked");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-row task-20 ") && line.contains(" chosen")));
    inside(&mut app);
    assert!(host.ok(&["projects", "actions", folder.to_str().unwrap()]).contains(r#""name":"Task:20","command":"npm run task:20""#));
    // Back up; then Add Action shows the row it is written for.
    app.ask(&format!("wheel {x} {y} 400"));
    see(&mut app, "\nactions-row step-1 ");
    assert!(!app.scene().contains("\nactions-button new "), "{}", app.scene());
    app.click("actions-button add-action");
    see(&mut app, "\nactions-button new ");
    inside(&mut app);
}

/// The sign that Settings' search field shows has the keys go there from
/// all of Settings, but not from a field of its own.
#[test]
fn a_slash_goes_to_the_search_of_settings_from_everywhere_but_a_field() {
    let host = Client::new();
    let mut app = orbit(&host);
    let has_keys = |app: &mut App| app.scene().lines().any(|line| line.starts_with("setting search ") && line.contains(" focus"));
    for section in ["settings general", "settings projects", "settings agents", "computers"] {
        app.ask(section);
        see(&mut app, "\nsetting card ");
        app.still();
        assert!(!has_keys(&mut app), "{section}: {}", app.scene());
        type_keys(&mut app, "/");
        until(|| has_keys(&mut app));
        assert_eq!(searched(&mut app), "", "{section}");
        type_keys(&mut app, "a/b");
        until(|| searched(&mut app) == "a/b");
        // Esc lets go of what is searched for.
        send_key(&mut app, ESCAPE, 0);
        until(|| searched(&mut app).is_empty());
        app.click("setting close");
        until(|| !app.scene().contains("\nsetting card "));
    }
    // In a field it is a letter like any other.
    at_orbits_actions(&mut app);
    app.click("projects-part new-work");
    app.click("projects-field branch");
    type_keys(&mut app, "x/y");
    until(|| app.scene().lines().any(|line| line.starts_with("projects-field branch ") && line.contains(" focused") && line.contains("x/y")));
    assert!(!has_keys(&mut app), "{}", app.scene());
}

/// The setup of a project is changed from the New Work page in Settings,
/// which stands over the page and has the commands that are its own: Select
/// All is of its field, Find of its search, Close closes Settings, and what
/// was written on the page stands there whole.
#[test]
fn settings_over_the_new_workspace_page_has_select_all_find_and_close() {
    let host = Client::new();
    let mut app = orbit(&host);
    let folder = host.0.join("Orbit");
    super::shipping::git_in(&folder, &host.0, &["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-q", "--allow-empty", "-m", "Start"]);
    host.ok(&["projects", "setup", folder.to_str().unwrap(), "--set", "pnpm install"]);
    app.ask("focus in");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    type_keys(&mut app, "Fix the login");
    until(|| app.scene().contains("Fix the login"));
    app.ask("command 43"); // the card of where the work goes, at its setup
    see(&mut app, "\nbutton new-setup-edit ");
    app.click("button new-setup-edit");
    let setup = |app: &mut App, command: &str| until(|| app.scene().lines().any(|line| line.starts_with("projects-field setup ") && line.split(" | ").nth(1) == Some(command)));
    setup(&mut app, "pnpm install");
    app.click("projects-field setup");
    app.ask("select-all");
    type_keys(&mut app, "make deps");
    setup(&mut app, "make deps");
    app.ask("command 8");
    type_keys(&mut app, "dark");
    until(|| searched(&mut app) == "dark");
    app.ask("command 7");
    until(|| !app.scene().contains("\nsetting card "));
    let scene = app.scene();
    assert!(scene.contains("new-workspace page ") && scene.contains("Fix the login"), "{scene}");
}

/// Settings over the message of a commit has what is typed, chosen and
/// pressed, also where it covers the panel; the message is as it was.
#[test]
fn settings_over_the_message_of_a_commit_has_what_is_typed_and_pressed() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    std::fs::write(host.0.join("Orbit/notes.txt"), "one\n").unwrap();
    let mut app = orbit(&host);
    app.ask("resize 1000 700");
    app.ask("focus in");
    let message = |app: &mut App| app.scene().lines().any(|line| line.starts_with("ship message ") && line.contains(" text Draw less | "));
    app.ask("command 79"); // the right panel
    see(&mut app, "\nship message ");
    app.click("ship message");
    type_keys(&mut app, "Draw less");
    until(|| message(&mut app));
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    app.ask("command 8");
    type_keys(&mut app, "dark");
    until(|| searched(&mut app) == "dark");
    app.ask("select-all");
    type_keys(&mut app, "sound");
    until(|| searched(&mut app) == "sound");
    // The switch of the sounds stands over the panel.
    let scene = app.scene();
    let ([x, y, ..], panel) = (rect_of(&scene.replace(" on\n", "\n"), "setting sounds "), rect_of(&scene, "panel right "));
    assert!(x > panel[0] && y > panel[1], "{scene}");
    app.click("setting sounds");
    until(|| app.scene().lines().any(|line| line.starts_with("setting sounds ") && line.ends_with(" off")));
    app.click("setting close");
    until(|| !app.scene().contains("\nsetting card "));
    assert!(message(&mut app), "{}", app.scene());
}

/// A right click presses nothing on a page: no tab of a project's nor a
/// button of the agents' in Settings, and no step of Welcome.
#[test]
fn a_right_click_on_a_page_presses_nothing_there() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", "#!/bin/sh\necho '2.1.0 (Claude Code)'\n");
    let mut app = orbit(&host);
    let add = at_orbits_actions(&mut app);
    app.right_click("projects-part new-work");
    app.right_click("button projects-add-action");
    app.still();
    let scene = app.scene();
    assert!(!scene.contains("\nactions-page sheet ") && rect_of(&scene, "button projects-add-action ") == add, "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("projects-part actions ") && line.contains(" chosen")), "{scene}");
    app.ask("settings agents");
    see(&mut app, "\nbutton agents-add local");
    app.right_click("button agents-add local");
    app.still();
    assert!(!app.scene().contains("\nagents-form add "), "{}", app.scene());
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    app.ask("command 360");
    see(&mut app, "\nwelcome-step look ");
    let shown = |app: &mut App| app.scene().lines().find(|line| line.starts_with("welcome-step ") && line.ends_with(" shown")).map(str::to_owned);
    let first = shown(&mut app);
    app.right_click("welcome-step look");
    app.still();
    assert_eq!(shown(&mut app), first);
    app.click("welcome-step look");
    until(|| shown(&mut app).is_some_and(|line| line.starts_with("welcome-step look ")));
}

/// The sheet is gone, and Settings stands as it stood: the same section,
/// the same project, scrolled as far.
#[track_caller]
fn given_back(app: &mut App, add: [i32; 4]) {
    until(|| !app.scene().contains("\nactions-page sheet "));
    let scene = app.scene();
    assert!(scene.contains("\nsetting card ") && scene.contains("\nsetting-page projects "), "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("projects-row Orbit ") && line.contains(" chosen")), "{scene}");
    assert_eq!(rect_of(&scene, "button projects-add-action "), add, "{scene}");
}

#[test]
fn the_actions_sheet_opened_from_settings_stands_over_it_and_gives_it_back_as_it_was() {
    let host = Client::new();
    let mut app = orbit(&host);
    let add = at_orbits_actions(&mut app);
    // + Add Action: the sheet over Settings, on a new action, its name to
    // type; Settings stays under it.
    app.click("button projects-add-action");
    see(&mut app, "\nactions-page sheet ");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-field name ") && line.contains(" focused")));
    let scene = app.scene();
    assert!(scene.contains("\nsetting card ") && scene.contains("\nactions-button add-action "), "{scene}");
    assert!(!scene.lines().any(|line| line.starts_with("actions-row ") && line.contains(" chosen")), "{scene}");
    // Esc leaves the field, then closes the sheet alone.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().lines().any(|line| line.starts_with("actions-field name ") && line.contains(" focused")));
    send_key(&mut app, ESCAPE, 0);
    given_back(&mut app, add);
    // Edit…: the sheet on the action. ⌘W closes the sheet alone.
    app.click("button projects-edit-action");
    see(&mut app, "\nactions-page sheet ");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-row dev ") && line.contains(" chosen")));
    app.ask("command 7");
    given_back(&mut app, add);
    // Its ×, the same.
    app.click("button projects-edit-action");
    see(&mut app, "\nactions-button close ");
    app.click("actions-button close");
    given_back(&mut app, add);
    // A press outside the sheet closes it, and is not Settings' press: the
    // list of sections under it keeps Projects.
    app.click("button projects-edit-action");
    see(&mut app, "\nactions-page sheet ");
    let scene = app.scene();
    let (sheet, general) = (rect_of(&scene, "actions-page sheet "), rect_of(&scene, "setting section-general "));
    let (x, y) = (general[0] + 8, general[1] + general[3] / 2);
    assert!(x < sheet[0], "{scene}");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {x} {y}"));
    given_back(&mut app, add);
    // The question of Remove, in the sheet's head: its Cancel puts away
    // the question alone.
    app.click("button projects-edit-action");
    assert!(app.menu_from("actions-button more").contains(&"Remove Action…".to_owned()));
    app.choose("Remove Action…");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-head asks ") && line.ends_with("| Remove Dev? Its key goes with it.")));
    app.click("actions-button cancel");
    until(|| !app.scene().contains("\nactions-head asks "));
    assert!(app.scene().contains("\nactions-page sheet "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    given_back(&mut app, add);
    // Esc again closes Settings.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nsetting card "));
}

/// The keys that edit text do so in the fields of Settings' pages and of a
/// project's actions as in every other: one that a menu has as well, as
/// Linux's to the start of the text, closed what was being written in.
#[test]
fn the_keys_of_text_edit_the_fields_of_settings_pages_and_of_a_projects_actions() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", "#!/bin/sh\necho '2.1.0 (Claude Code)'\n");
    let mut app = orbit(&host);
    let write_over = |app: &mut App, field: &str| {
        app.click(field);
        app.ask("commit Half of it");
        // To the start of what is written, choosing it.
        if cfg!(target_os = "linux") { send_key(app, 0x73, 0x60000) } else { send_key(app, 0x7b, 0x120000) }
        app.ask("commit Whole");
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("{field} ")) && line.contains("| Whole")));
        assert!(app.scene().contains("\nsetting card "), "{}", app.scene());
    };
    at_orbits_actions(&mut app);
    app.click("button projects-add-action");
    see(&mut app, "\nactions-page sheet ");
    write_over(&mut app, "actions-field command");
    app.click("actions-button close");
    until(|| !app.scene().contains("\nactions-page sheet "));
    app.click("projects-part setup");
    write_over(&mut app, "projects-field setup");
    app.ask("settings agents");
    app.click("button agents-add local");
    write_over(&mut app, "agents-field add");
}

/// A letter of two keys, as é where ´ is a dead key, and what an input
/// method makes are typed in the fields of Settings' pages and of a
/// project's actions as in every other. The key that ends it does nothing
/// else there: Return adds no action whose name it only confirms.
#[test]
fn a_letter_made_of_two_keys_is_typed_on_settings_pages_and_in_a_projects_actions() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", "#!/bin/sh\necho '2.1.0 (Claude Code)'\n");
    let mut app = orbit(&host);
    let says = |app: &mut App, field: &str, words: &str| until(|| app.scene().lines().any(|line| line.starts_with(&format!("{field} ")) && line.contains(&format!("| {words}"))));
    let write = |app: &mut App, field: &str| {
        app.click(field);
        type_keys(app, "Caf");
        type_made(app, &host);
        type_keys(app, " noir");
        says(app, field, "Café noir");
    };
    at_orbits_actions(&mut app);
    app.click("button projects-add-action");
    see(&mut app, "\nactions-page sheet ");
    write(&mut app, "actions-field name");
    write(&mut app, "actions-field command");
    app.click("actions-field name");
    app.ask("select-all");
    // On a Mac no input method is at work in a window that is not in front.
    let made = if cfg!(target_os = "linux") {
        app.ask("mark 2 にほん");
        app.ask("key down 24 0 e697a5e69cac 0d 0d");
        "日本"
    } else {
        type_keys(&mut app, "Night");
        "Night"
    };
    says(&mut app, "actions-field name", made);
    assert!(app.scene().lines().any(|line| line.starts_with("actions-field name ") && line.contains(" focused")), "{}", app.scene());
    let folder = host.0.join("Orbit");
    assert!(!host.ok(&["projects", "actions", folder.to_str().unwrap()]).contains("noir"));
    app.click("actions-button close");
    until(|| !app.scene().contains("\nactions-page sheet "));
    app.click("projects-part setup");
    write(&mut app, "projects-field setup");
    app.ask("settings agents");
    app.click("button agents-add local");
    write(&mut app, "agents-field add");
}

/// What is typed on a page of Settings is kept as another section shows and
/// as Settings closes, as it is by a press elsewhere on the page. What its
/// computer or the page itself would not take is said in the window then:
/// it was gone without a word.
#[test]
fn what_is_typed_on_a_page_of_settings_is_kept_as_another_section_shows_and_as_settings_closes() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", "#!/bin/sh\necho '2.1.0 (Claude Code)'\n");
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "[claude]\nname = Personal\n\n[claude@work]\nname = Work\n").unwrap();
    let profiles = host.0.join("config/profiles");
    let kept = |words: &str| until(|| std::fs::read_to_string(&profiles).unwrap().contains(words));
    let mut app = orbit(&host);
    let write = |app: &mut App, page: &str, row: &str, field: &str, words: &str| {
        app.ask(&format!("settings {page}"));
        app.click(row);
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("{row} ")) && line.contains(" chosen")));
        app.click(field);
        app.ask("command 21");
        app.ask(&format!("commit {words}"));
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("{field} ")) && line.contains(&format!("| {words}"))));
    };
    let said = |app: &mut App, words: &str| until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.ends_with(words)));
    let work = "agents-account local.claude@work";
    write(&mut app, "agents", work, "agents-field name", "Errands");
    app.click("setting section-general");
    kept("name = Errands");
    write(&mut app, "agents", work, "agents-field arguments", "--chrome");
    app.click("setting close");
    kept("arguments = --chrome");
    // What cannot be is said, by the page as by the computer.
    write(&mut app, "agents", work, "agents-field arguments", "--say 'half");
    app.click("setting section-general");
    said(&mut app, " Claude Code · Errands was not changed. A quote is left open.");
    write(&mut app, "agents", work, "agents-field arguments", "--resume x");
    send_key(&mut app, ESCAPE, 0);
    app.click("agents-field arguments");
    // A project's, the same.
    app.ask("settings projects");
    app.click("projects-row Orbit");
    app.click("projects-part setup");
    write(&mut app, "projects", "projects-row Orbit", "projects-field setup", "pnpm install");
    app.click("setting section-general");
    let folder = host.0.join("Orbit");
    until(|| host.ok(&["projects", "setup", folder.to_str().unwrap()]).contains("pnpm install"));
}

#[test]
fn the_actions_sheet_opened_from_the_window_closes_as_before() {
    let host = Client::new();
    let mut app = orbit(&host);
    // File › Edit Actions…: the sheet alone, on the first action.
    app.ask("command 212");
    see(&mut app, "\nactions-page sheet ");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-row dev ") && line.contains(" chosen")));
    let scene = app.scene();
    assert!(!scene.contains("\nsetting card "), "{scene}");
    // Its head: the name and the project, Add Action, "…" and ×.
    for part in ["actions-head name ", "actions-head project ", "actions-button add-action ", "actions-button more ", "actions-button close "] {
        assert!(scene.contains(&format!("\n{part}")), "{part} {scene}");
    }
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nactions-page sheet "));
    assert!(!app.scene().contains("\nsetting card "), "{}", app.scene());
    // Settings opened over it takes the window: the sheet goes, and Esc
    // leaves Settings with nothing under it.
    app.ask("command 212");
    see(&mut app, "\nactions-page sheet ");
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    assert!(!app.scene().contains("\nactions-page sheet "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nsetting card "));
    assert!(!app.scene().contains("\nactions-page sheet "), "{}", app.scene());
    // Asked for from the menu bar while Settings shows, it takes the window
    // as before: Settings goes, and Esc leaves nothing.
    app.ask("settings projects");
    see(&mut app, "\nsetting card ");
    app.ask("command 212");
    see(&mut app, "\nactions-page sheet ");
    assert!(!app.scene().contains("\nsetting card "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nactions-page sheet "));
    assert!(!app.scene().contains("\nsetting card "), "{}", app.scene());
}

/// A project's setup is changed on its page in Settings: Edit Setup… leads
/// there, from the sheet alone and from the one over Settings.
#[test]
fn edit_setup_leads_to_the_page_where_the_setup_is_changed() {
    let host = Client::new();
    let mut app = orbit(&host);
    let folder = host.0.join("Orbit");
    host.ok(&["projects", "setup", folder.to_str().unwrap(), "--set", "pnpm install"]);
    let there = |app: &mut App| {
        until(|| app.scene().lines().any(|line| line.starts_with("projects-part setup ") && line.contains(" chosen")));
        let scene = app.scene();
        assert!(!scene.contains("\nactions-page sheet ") && !scene.contains("\nnew-workspace page "), "{scene}");
        assert!(scene.lines().any(|line| line.starts_with("projects-row Orbit ") && line.contains(" chosen")), "{scene}");
        // The page says "Reading the setup…" until it has it.
        until(|| app.scene().lines().any(|line| line.starts_with("projects-field ") && line.contains("| pnpm install |")));
    };
    app.ask("command 212");
    see(&mut app, "\nactions-row setup ");
    app.click("actions-row setup");
    see(&mut app, "\nactions-button edit-setup ");
    app.click("actions-button edit-setup");
    there(&mut app);
    // From the sheet over Settings, which was on the project's actions.
    app.click("projects-part actions");
    see(&mut app, "\nbutton projects-add-action ");
    app.click("button projects-add-action");
    see(&mut app, "\nactions-row setup ");
    app.click("actions-row setup");
    see(&mut app, "\nactions-button edit-setup ");
    app.click("actions-button edit-setup");
    there(&mut app);
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nsetting card "));
}

/// What is typed in the sheet is lost by no press: a new action's words are
/// there again after another row and after ×, and a press as a field is left
/// does what it says, once what the field says is kept.
#[test]
fn what_is_typed_in_the_actions_sheet_outlives_every_press_and_no_press_is_lost() {
    let host = Client::new();
    let mut app = orbit(&host);
    let folder = host.0.join("Orbit");
    let folder = folder.to_str().unwrap();
    host.ok(&["projects", "actions", folder, "add", "Test", "pnpm test", "--icon", "test"]);
    let field = |app: &mut App, name: &str| {
        let scene = app.scene();
        let line = scene.lines().find(|line| line.starts_with(&format!("actions-field {name} "))).unwrap_or_else(|| panic!("{scene}")).to_owned();
        line.rsplit(" | ").next().unwrap().to_owned()
    };
    let chosen = |app: &mut App, row: &str| until(|| app.scene().lines().any(|line| line.starts_with(row) && line.contains(" chosen")));
    app.ask("command 212");
    see(&mut app, "\nactions-page sheet ");
    chosen(&mut app, "actions-row dev ");
    app.click("actions-button new");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-field name ") && line.contains(" focused")));
    app.ask("commit Serve");
    app.click("actions-row test");
    chosen(&mut app, "actions-row test ");
    assert_eq!(field(&mut app, "name"), "Test");
    app.click("actions-button new");
    until(|| field(&mut app, "name") == "Serve");
    // Closed and opened again, on them; its command is what is left to type.
    app.click("actions-button close");
    until(|| !app.scene().contains("\nactions-page sheet "));
    app.ask("command 212");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-field command ") && line.contains(" focused")));
    assert_eq!(field(&mut app, "name"), "Serve");
    // A name changed, and another row pressed once: both are done.
    app.click("actions-row dev");
    chosen(&mut app, "actions-row dev ");
    app.click("actions-field name");
    app.ask("commit  Server");
    app.click("actions-row test");
    chosen(&mut app, "actions-row test ");
    assert!(app.scene().lines().any(|line| line.starts_with("actions-row dev-server ") && line.ends_with("| Dev Server")), "{}", app.scene());
    // And ×: it closes, and the command is kept.
    app.click("actions-field command");
    app.ask("commit  --watch");
    app.click("actions-button close");
    until(|| !app.scene().contains("\nactions-page sheet "));
    let list = host.ok(&["projects", "actions", folder]);
    assert!(list.contains("pnpm test --watch") && list.contains("Dev Server"), "{list}");
}

/// A command changed while the action's new name is on its way is kept as
/// the name is, though the sheet goes for Settings before that is answered:
/// the action's id is another one then.
#[test]
fn an_actions_new_name_and_command_are_both_kept_though_the_sheet_goes_at_once() {
    let host = Client::new();
    let mut app = orbit(&host);
    let folder = host.0.join("Orbit");
    app.ask("command 212");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-row dev ") && line.contains(" chosen")));
    app.click("actions-field name");
    app.ask("commit  Server");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-field name ") && line.ends_with(" | Dev Server")));
    // Its computer answers only once the sheet is gone.
    let core = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-STOP", &core]).status().unwrap().success());
    let held = PausedBridge(Some(core));
    app.click("actions-field command");
    app.ask("commit  --watch");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-field command ") && line.ends_with(" | pnpm dev --watch")));
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    drop(held);
    until(|| {
        let list = host.ok(&["projects", "actions", folder.to_str().unwrap()]);
        list.contains("Dev Server") && list.contains("pnpm dev --watch")
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!app.scene().contains("no action called"), "{}", app.scene());
}

/// What a project would not take of an action is said also where its sheet
/// was closed before the answer: over Settings, which hid it until it was
/// closed too.
#[test]
fn what_a_project_refuses_of_an_action_once_its_sheet_is_closed_is_said_over_settings() {
    let host = Client::new();
    let mut app = orbit(&host);
    host.ok(&["projects", "actions", host.0.join("Orbit").to_str().unwrap(), "add", "Serve", "pnpm serve"]);
    at_orbits_actions(&mut app);
    app.click("button projects-add-action");
    app.click("actions-row dev");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-row dev ") && line.contains(" chosen")));
    app.click("actions-field name");
    app.ask("command 21");
    app.ask("commit Serve");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-field name ") && line.ends_with(" | Serve")));
    // Its computer answers only once the sheet is gone.
    let core = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-STOP", &core]).status().unwrap().success());
    let held = PausedBridge(Some(core));
    app.ask("command 7");
    app.ask("command 7");
    until(|| !app.scene().contains("\nactions-page "));
    see(&mut app, "\nsetting card ");
    drop(held);
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.ends_with(" This project has an action called Serve already.")));
    see(&mut app, "\nsetting card ");
}

/// A right press on a project's row chooses it, and offers where the
/// pointer is what the "…" of its page does.
#[test]
fn a_right_press_on_a_projects_row_offers_what_its_page_does() {
    let host = Client::new();
    let mut app = orbit(&host);
    at_orbits_actions(&mut app);
    let chosen = |app: &mut App| app.scene().lines().any(|line| line.starts_with("projects-row Orbit ") && line.contains(" chosen"));
    app.click("projects-row all");
    until(|| !chosen(&mut app));
    app.still();
    let (x, y) = app.center_of("projects-row Orbit");
    let menu = app.menu_of("projects-row Orbit");
    assert!(chosen(&mut app) && app.scene().contains(&format!("\nmenu shown {x} {y} ")), "{x} {y}: {}", app.scene());
    app.choose("Remove from Moonship…");
    see(&mut app, "Remove “Orbit” from Moonship?");
    app.click("remove-project cancel");
    until(|| !app.scene().contains("\nremove-project card "));
    assert_eq!(app.menu_from("button projects-more"), menu);
}

/// Remove from Moonship…, in a project's "…", is asked in a question over
/// Settings, as it is from the list: Esc and Cancel give Settings back as it
/// was. Removed, its tab is closed and the page shows all projects and says
/// where its files are.
#[test]
fn a_projects_remove_is_asked_over_settings_which_stays_as_it_was() {
    let host = Client::new();
    let mut app = orbit(&host);
    let add = at_orbits_actions(&mut app);
    let ask = |app: &mut App| {
        let menu = app.menu_from("button projects-more");
        assert!(menu.contains(&"Pin to Top".to_owned()) && menu.contains(&"Archive".to_owned()) && menu.last().map(String::as_str) == Some("Remove from Moonship…"), "{menu:?}");
        app.choose("Remove from Moonship…");
        see(app, "\nremove-project card ");
        let scene = app.scene();
        assert!(scene.contains("Remove “Orbit” from Moonship?"), "{scene}");
        see(app, "\nremove-project-says Plain The folder and everything in it stay where they are.\n");
        let scene = app.scene();
        assert!(scene.lines().any(|line| line.starts_with("remove-project-says Plain Its tab closes: ")), "{scene}");
        // Asked over Settings, which stays under it.
        assert!(scene.contains("\nsetting-page projects "), "{scene}");
    };
    ask(&mut app);
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nremove-project card "));
    let scene = app.scene();
    assert!(scene.contains("\nsetting-page projects ") && scene.lines().any(|line| line.starts_with("projects-row Orbit ") && line.contains(" chosen")), "{scene}");
    assert_eq!(rect_of(&scene, "button projects-add-action "), add, "{scene}");
    ask(&mut app);
    app.click("remove-project cancel");
    until(|| !app.scene().contains("\nremove-project card "));
    assert_eq!(rect_of(&app.scene(), "button projects-add-action "), add);
    ask(&mut app);
    app.click("remove-project remove");
    until(|| app.scene().lines().any(|line| line.starts_with("projects-says ") && line.ends_with(" | Orbit is no longer in Moonship. Its files are where they were.")));
    until(|| !app.scene().contains("\nprojects-row Orbit "));
    let scene = app.scene();
    assert!(scene.contains("\nsetting-page projects ") && scene.lines().any(|line| line.starts_with("projects-row all ") && line.contains(" chosen")), "{scene}");
    assert!(host.0.join("Orbit").is_dir() && host.ok(&["layout"]).matches("tab ").count() == 0);
}

/// Settings opened from New Work, as New Profile… of its agents opens
/// it, has the whole of its place: the page waits under it as a diff page
/// does, with what was written on it. It was drawn through Settings.
#[test]
fn settings_over_a_new_workspace_draws_whole_and_gives_it_back() {
    let host = Client::new();
    let mut app = orbit(&host);
    app.ask("command 81");
    see(&mut app, "\nnew-workspace page ");
    app.ask("commit Half written");
    until(|| app.scene().contains("Half written"));
    app.ask("settings projects");
    see(&mut app, "\nsetting card ");
    let scene = app.scene();
    assert!(!scene.contains("\nnew-workspace page ") && !scene.contains("Half written"), "{scene}");
    // A letter typed there is not the page's.
    app.ask("commit , and more");
    send_key(&mut app, ESCAPE, 0);
    see(&mut app, "\nnew-workspace page ");
    let scene = app.scene();
    assert!(!scene.contains("\nsetting card ") && scene.contains("Half written") && !scene.contains("and more"), "{scene}");
}
