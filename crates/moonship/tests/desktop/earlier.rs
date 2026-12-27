//! A computer that still runs an earlier Moonship. The window does there what
//! that one can do, and does not offer the rest.
use super::*;

const RETURN: &str = "key down 24 0 0d 0d 0d";
const ESCAPE: &str = "key down 35 0 1b 1b 1b";

/// A window here, a project over there with a commit and a file that is not
/// in it, and its shell in front.
fn window(pair: &Pair) -> App {
    let folder = pair.there.0.join("Orbit");
    github_fixture(&pair.there);
    let commit = ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-qm", "First", "--allow-empty"];
    assert!(Command::new("git").args(commit).current_dir(&folder).env("HOME", &pair.there.0).env("GIT_CONFIG_NOSYSTEM", "1").status().unwrap().success());
    std::fs::write(folder.join("notes.txt"), "First\nSecond\n").unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    app
}

#[test]
fn an_earlier_computer_shows_what_changed_and_is_asked_for_no_next_step() {
    for version in ["0.15", "0.16"] {
        let pair = Pair::earlier(version);
        let mut app = window(&pair);
        see(&mut app, "\nship-file 0 ");
        let scene = app.scene();
        assert!(scene.lines().any(|line| line.starts_with("ship-file 0 ") && line.ends_with(" A notes.txt")), "{version}: {scene}");
        for later in ["ship next ", "ship more ", "ship off ", "ship empty ", "ship reason ", "Update "] {
            assert!(!scene.contains(later), "{version} has {later:?}: {scene}");
        }
        app.click("ship-file 0");
        until(|| app.scene().lines().any(|line| line.starts_with("change-line ") && line.ends_with(" +Second")));
        assert!(!app.scene().contains("change empty "), "{version}: {}", app.scene());
    }
}

#[test]
fn an_earlier_computer_puts_work_on_a_branch_with_the_name_it_was_given() {
    for version in ["0.15", "0.16"] {
        let pair = Pair::earlier(version);
        let mut app = window(&pair);
        app.click("button new-workspace");
        // One that keeps no two rows of a folder apart puts work on a branch
        // unless told; the other in the folder, as every computer does.
        if version != "0.15" {
            until(|| app.scene().contains(" New Branch | From main, in a folder of its own\n"));
            app.click("new-place branch");
        }
        until(|| app.scene().lines().any(|line| line.starts_with("new-place branch ") && line.ends_with(" holds New Branch | Named after your task, from main")));
        // It could not tell an agent what to do: the words are a name.
        assert!(app.scene().lines().any(|line| line.starts_with("new-hint field ") && line.contains(" Name it, or just start")), "{version}: {}", app.scene());
        app.ask("commit Better search");
        app.ask(RETURN);
        until(|| app.row("studio.Better_search").is_some_and(|row| row.front && row.terminal == "2" && row.aside == "Orbit"));
        let list = pair.there.ok(&["projects", "list"]);
        assert!(list.contains("\"branch\":\"ms/better-search\""), "{version}: {list}");
    }
}

#[test]
fn work_in_a_folder_of_a_0_15_computer_is_a_tab_of_its_row_and_the_card_says_so() {
    let pair = Pair::earlier("0.15");
    let mut app = window(&pair);
    app.click("button new-workspace");
    see(&mut app, "\nnew-workspace page ");
    // It keeps no two apart in one folder: a new branch is where its work
    // goes, until the folder is chosen.
    until(|| app.scene().lines().any(|line| line.starts_with("new-place branch ") && line.contains(" holds ")));
    app.click("new-place folder");
    see(&mut app, " It opens as a tab of Orbit. Update Moonship on studio to keep it apart.\n");
    app.ask("commit Reading list");
    app.ask(RETURN);
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front && row.terminal == "2"));
    let scene = app.scene();
    assert_eq!((scene.matches("\ntab ").count(), scene.matches("\nworkspace studio.").count()), (2, 1), "{scene}");
}

#[test]
fn a_workspace_of_an_earlier_computer_only_leaves_the_list_and_its_files_stay() {
    let pair = Pair::earlier("0.16");
    let mut app = window(&pair);
    let list = pair.there.ok(&["projects", "list"]);
    pair.there.ok(&["projects", "create", first_workspace(&list), "Search"]);
    // It does not tell when its person last wrote there: its projects are shut.
    see(&mut app, "\nfold studio.Orbit ");
    app.click("fold studio.Orbit");
    see(&mut app, "\nworkspace studio.Search ");
    app.click("workspace studio.Search");
    until(|| app.row("studio.Search").is_some_and(|row| row.front && row.terminal == "2"));
    let menu = app.menu_of("workspace studio.Search");
    assert!(menu.iter().all(|item| item != "Rename…" && item != "Delete…"), "{menu:?}");
    app.choose("Remove from List…");
    see(&mut app, " Close its tab first, or update Moonship on studio.\n");
    assert!(app.scene().lines().any(|line| line.starts_with("delete confirm ") && line.ends_with(" off")), "{}", app.scene());
    app.ask(ESCAPE);
    pair.there.ok(&["close", "2"]);
    until(|| app.row("studio.Search").is_some_and(|row| row.terminal == "0"));
    app.menu_of("workspace studio.Search");
    app.choose("Remove from List…");
    see(&mut app, " Its folder and its branch stay where they are.\n");
    app.click("delete confirm");
    until(|| app.row("studio.Search").is_none() && !pair.there.ok(&["projects", "list"]).contains("\"name\":\"Search\""));
    let trees = Command::new("git").args(["worktree", "list", "--porcelain"]).current_dir(pair.there.0.join("Orbit")).output().unwrap();
    let trees = String::from_utf8(trees.stdout).unwrap();
    assert!(trees.contains("\nbranch refs/heads/ms/search\n"), "{trees}");
    let folder = trees.lines().find_map(|line| line.strip_prefix("worktree ").filter(|folder| folder.ends_with("/search"))).unwrap();
    assert!(std::path::Path::new(folder).is_dir(), "{trees}");
}

/// It takes a project out only once its tabs are closed, and the earliest
/// lets go of its rows one by one: the question says what can be done.
#[test]
fn a_project_leaves_an_earlier_computer_once_its_tabs_are_closed() {
    for version in ["0.26", "0.30"] {
        let pair = Pair::earlier(version);
        let mut app = window(&pair);
        let ask = |app: &mut App| {
            see(app, "\nprojects-ready\n");
            app.menu_of("workspace studio.Orbit");
            app.choose("Remove from Moonship…");
            see(app, " Remove “Orbit” from Moonship?\n");
            until(|| !app.scene().contains("\nremove-project-says Plain Looking at what goes…\n"));
            app.scene().lines().filter_map(|line| line.strip_prefix("remove-project-says ")).map(str::to_owned).collect::<Vec<_>>()
        };
        assert_eq!(ask(&mut app), ["Busy Close its tab first, or update Moonship on studio."], "{version}");
        app.click("remove-project remove");
        assert!(app.scene().contains("\nremove-project card ") && pair.there.ok(&["layout"]).contains("tab 1"), "{version}");
        app.click("remove-project cancel");
        pair.there.ok(&["close", "1"]);
        until(|| !app.scene().contains("\ntab 1 "));
        assert_eq!(ask(&mut app), ["Plain Its row leaves the list.", "Plain Its settings here go.", "Plain The folder and everything in it stay where they are."], "{version}");
        app.click("remove-project remove");
        until(|| app.row("studio.Orbit").is_none());
        assert!(!pair.there.ok(&["projects", "list"]).contains("Orbit") && pair.there.0.join("Orbit/notes.txt").exists(), "{version}");
    }
}
