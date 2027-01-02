//! One list for every computer: going from one to another, and one that is
//! lost while it is in front.
use super::*;

/// Two workspaces on each computer, and a window on this one. Both use the
/// same names and the same Terminal numbers.
pub(super) fn both(pair: &Pair) -> App {
    both_by(pair, &mut pair.here.command(&["app", "--control"]))
}

fn both_by(pair: &Pair, command: &mut Command) -> App {
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Orbit", "Orbit shell");
        terminal_in(host, "Atlas", "Atlas shell");
        host.ok(&["focus", "1"]);
    }
    let mut app = App::launch(command.env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
    app.ask("resize 1280 800");
    until(|| app.row("studio.Atlas").is_some() && app.row("local.Atlas").is_some() && app.scene().contains("\npane 1 "));
    app
}

/// The window's look at the list of computers, which it takes once a second:
/// held back, it is a slow disk's, and the window knows what it knew before.
pub(super) struct List(pub(super) PathBuf);

impl List {
    /// Returns once the window waits for it.
    pub(super) fn hold(&self) {
        let waits = self.0.with_extension("waits");
        let _ = std::fs::remove_file(&waits);
        std::fs::write(&self.0, []).unwrap();
        until(|| waits.exists());
    }

    pub(super) fn release(&self) {
        std::fs::remove_file(&self.0).unwrap();
    }
}

/// As [`both`], with that.
pub(super) fn both_and_list(pair: &Pair) -> (App, List) {
    let list = List(pair.here.lab().join("list.held"));
    let app = both_by(pair, pair.here.command(&["app", "--control"]).env("MOONSHIP_TEST_COMPUTERS_GATE", &list.0));
    (app, list)
}

/// The workspaces of the list from its top, as they can be seen.
fn rows(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|line| line.strip_prefix("workspace ")).map(|line| line.split(' ').next().unwrap().to_owned()).collect()
}

/// Waits until this workspace is in front, and what is typed goes to its
/// Terminal alone.
#[track_caller]
pub(super) fn works_in(app: &mut App, pair: &Pair, name: &str, id: &str, text: &str) {
    let (computer, _) = name.split_once('.').unwrap();
    see(app, &format!("active-computer {computer} "));
    // In front it may be before it told its projects: what is typed by then
    // goes nowhere, and the window says so.
    let there = |scene: String| scene.contains(&format!("\npane {id} ")) && !scene.contains("\nopening connecting ");
    let deadline = patience();
    while !app.row(name).is_some_and(|row| row.front) || !there(app.scene()) {
        assert!(std::time::Instant::now() < deadline, "{name} is not in front: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    app.ask(&format!("commit {text}"));
    let (host, other) = if computer == "local" { (&pair.here, &pair.there) } else { (&pair.there, &pair.here) };
    until(|| host.ok(&["read", id]).contains(text));
    for id in other.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")) {
        assert!(!other.ok(&["read", id.trim()]).contains(text), "{text} reached the other computer");
    }
}

/// The projects of all computers stand in one list by when each was last
/// written in, and the keys for rows count them from its top: by those one
/// goes from one to the other, and going there moves nothing.
#[test]
fn the_projects_of_all_computers_are_one_list_whose_rows_the_keys_count_also_in_a_shut_drawer() {
    let pair = Pair::new();
    for (host, folder) in [(&pair.there, "Atlas"), (&pair.here, "Atlas"), (&pair.there, "Orbit"), (&pair.here, "Orbit")] {
        super::list::a_second_later();
        terminal_in(host, folder, "Shell");
    }
    let mut app = App::launch(pair.here.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
    app.ask("resize 1280 800");
    let list = [("local.Orbit", "2"), ("studio.Orbit", "2"), ("local.Atlas", "1"), ("studio.Atlas", "1")];
    until(|| rows(&mut app) == list.map(|(name, _)| name) && app.scene().contains("\npane "));
    // Each says on which computer it is.
    let scene = app.scene();
    let on = |name: &str| scene.lines().find_map(|line| line.strip_prefix(&format!("heading {name} "))).map(|line| line.rsplit(' ').next().unwrap().to_owned());
    let here = if cfg!(target_os = "macos") { "This_Mac" } else { "This_Computer" };
    assert_eq!(list.map(|(name, _)| on(name).unwrap_or_default()), [here, "studio", here, "studio"], "{scene}");
    // A press of a key would hold what is shown, as somebody is there then.
    app.hold_list();
    for (at, (name, id)) in list.iter().enumerate().rev() {
        app.ask(&format!("command {}", 27 + at));
        works_in(&mut app, &pair, name, id, &format!("key-{at}"));
    }
    // A fifth row is not there.
    app.ask("command 31");
    works_in(&mut app, &pair, "local.Orbit", "2", "still-here");
    assert_eq!(rows(&mut app), list.map(|(name, _)| name));
    // What one begins there puts it on top, and with its drawer shut it is
    // counted as before.
    super::list::a_second_later();
    let agent = agent_in(&pair.there, "Atlas", &[("idle", "Ready", "Second look")]);
    see(&mut app, &format!("\nagent studio.{agent} "));
    until(|| rows(&mut app) == ["studio.Atlas", "local.Orbit", "studio.Orbit", "local.Atlas"]);
    app.click("fold studio.Atlas");
    until(|| !app.scene().contains(&format!("\nagent studio.{agent} ")));
    app.ask("command 30");
    works_in(&mut app, &pair, "local.Atlas", "1", "the-fourth");
    app.ask("command 27");
    works_in(&mut app, &pair, "studio.Atlas", "1", "in-a-shut-one");
}

#[test]
fn a_row_of_another_computer_opens_while_an_agent_works_here_and_its_row_goes_on_telling() {
    let pair = Pair::new();
    let mut app = both(&pair);
    let agent = r"printf '\033]7501;state=working:app=codex:msg=TWVhc3VyaW5n\007'; read x; printf '\033]7501;state=blocked:kind=question:app=codex:msg=V2hpY2ggb25lPw\007'; exec cat";
    let out = pair.here.command(&["open", "--", "sh", "-c", agent]).current_dir(pair.here.0.join("Atlas")).output().unwrap();
    assert!(out.status.success());
    until(|| app.row("local.Atlas").is_some_and(|row| row.state == "working" && row.says == "Measuring"));
    app.back_to("studio.Atlas");
    works_in(&mut app, &pair, "studio.Atlas", "2", "over-there");
    let row = app.row("local.Atlas").unwrap();
    assert_eq!((row.state.as_str(), row.front, row.says.as_str()), ("working", false, "Measuring"));
    pair.here.ok(&["write", "3", "\r"]);
    until(|| app.row("local.Atlas").is_some_and(|row| row.state == "waiting" && row.says == "Which one?" && row.terminal == "3"));
    // Its row leads to the agent that asks, not to the shell used last.
    app.click("agent local.3");
    see(&mut app, "active-computer local ");
    see(&mut app, "\npane 3 ");
    app.ask("commit this-one");
    until(|| pair.here.ok(&["read", "3"]).contains("this-one"));
}

#[test]
fn the_agents_of_another_computer_have_rows_as_the_ones_here_and_lead_to_them() {
    let pair = Pair::new();
    let mut app = both(&pair);
    let agent = agent_in(&pair.there, "Orbit", &[("working", "Reading", "Fix the list"), ("blocked:kind=question", "Which port?", "Fix the list")]);
    let name = format!("studio.{agent}");
    agent_reads(&mut app, &name, "working back now Fix the list | Reading");
    assert_eq!(app.menu_of(&format!("agent {name}")), ["Open", "Rename…", "Move to Another Project…", "Mark as Done", "Snooze…", "Mute Notifications", "Put to Sleep", "Close"]);
    pair.there.ok(&["write", &agent, "\r"]);
    agent_reads(&mut app, &name, "waiting back now Fix the list | Which port?");
    app.back_to("local.Atlas");
    see(&mut app, "\npane 2 ");
    app.click(&format!("agent {name}"));
    see(&mut app, "active-computer studio ");
    see(&mut app, &format!("\npane {agent} "));
    agent_reads(&mut app, &name, "waiting front now Fix the list | Which port?");
    // Shut there, its drawer says nothing of the project of that name here.
    app.click("fold studio.Orbit");
    until(|| agent_row(&mut app, &name).is_none());
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("fold studio.Orbit ") && line.ends_with(" folded 1 waiting")), "{scene}");
    assert!(!scene.contains("\nfold local.Orbit ") && scene.contains("\nworkspace local.Orbit "), "{scene}");
}

/// What is on another computer is named and closed at its row as what is on
/// this one, and taken back too, and the person stays where they are. What is
/// on a branch there is deleted there, where that asks.
#[test]
fn a_row_of_another_computer_is_named_and_closed_while_this_one_stays_in_front() {
    let pair = Pair::new();
    list::two_workspaces(&pair.there);
    let id = first_workspace(&pair.there.ok(&["projects", "list"])).to_owned();
    let shared = pair.there.ok(&["projects", "share", &id, "Pick the colours"]);
    let colours: String = shared.split(r#""terminal":"#).nth(1).unwrap().chars().take_while(char::is_ascii_digit).collect();
    pair.there.ok(&["write", &colours, "exec cat\r"]);
    let mut app = both(&pair);
    let agent = agent_in(&pair.there, "Orbit", &[("working", "Reading", "Fix the list")]);
    let name = format!("studio.{agent}");
    let stays = |app: &mut App| assert!(app.scene().contains("active-computer local ") && app.row("local.Orbit").is_some_and(|row| row.front), "{}", app.scene());
    agent_reads(&mut app, &name, "working back now Fix the list | Reading");
    // Its name is written where it stands, and is that computer's.
    app.menu_of(&format!("agent {name}"));
    app.choose("Rename…");
    see(&mut app, "\nrename card ");
    let (field, row) = (rect_of(&app.scene(), "rename card "), rect_of(&app.scene(), &format!("agent {name} ")));
    assert!(field[0] >= row[0] && field[0] + field[2] <= row[0] + row[2] && field[1] >= row[1] && field[1] + field[3] <= row[1] + row[3], "{}", app.scene());
    app.ask("commit Mend the list");
    send_key(&mut app, 0x24, 0);
    agent_reads(&mut app, &name, "working back now Mend the list | Reading");
    stays(&mut app);
    // Closed, Undo has it back for a while.
    let close = |app: &mut App| {
        assert_eq!(app.menu_of(&format!("agent {name}")).last().map(String::as_str), Some("Close"));
        app.choose("Close");
        until(|| agent_row(app, &name).is_none());
        assert_eq!(closing::toasts(app), ["Closed “Mend the list” | Undo"]);
        assert!(closing::lives(&pair.there, &agent));
        stays(app);
    };
    close(&mut app);
    closing::press_offer(&mut app);
    until(|| agent_row(&mut app, &name).is_some());
    stays(&mut app);
    close(&mut app);
    until(|| !closing::lives(&pair.there, &agent));
    assert!(agent_row(&mut app, &name).is_none());
    // Work of its own in the project's folder, named and closed as well. A
    // program that runs there is asked about first.
    see(&mut app, "\nworkspace studio.Pick_the_colours ");
    let menu = app.menu_of("workspace studio.Pick_the_colours");
    assert!(menu.contains(&"Rename…".to_owned()) && menu.last().is_some_and(|item| item == "Close"), "{menu:?}");
    app.choose("Rename…");
    see(&mut app, "\nrename card ");
    app.ask("commit Choose the colours");
    send_key(&mut app, 0x24, 0);
    until(|| app.row("studio.Choose_the_colours").is_some() && pair.there.ok(&["projects", "list"]).contains(r#""name":"Choose the colours""#));
    app.menu_of("workspace studio.Choose_the_colours");
    app.choose("Close");
    see(&mut app, "\nclose card ");
    assert!(app.scene().contains("\nclose-says Busy cat is still running.\n"), "{}", app.scene());
    app.click("close cancel");
    until(|| !app.scene().contains("\nclose card ") && app.row("studio.Choose_the_colours").is_some());
    app.menu_of("workspace studio.Choose_the_colours");
    app.choose("Close");
    see(&mut app, "\nclose card ");
    app.click("close confirm");
    until(|| app.row("studio.Choose_the_colours").is_none());
    stays(&mut app);
    until(|| !closing::lives(&pair.there, &colours));
    let menu = app.menu_of("workspace studio.Search");
    assert!(menu.contains(&"Rename…".to_owned()) && menu.last().is_some_and(|item| item == "Delete…"), "{menu:?}");
    app.choose("Delete…");
    see(&mut app, "active-computer studio ");
    see(&mut app, "\ndelete card ");
}

/// Whether the person let go of studio, by which its projects leave the list.
#[track_caller]
pub(super) fn offline(app: &mut App) -> bool {
    let scene = app.scene();
    let away = scene.contains("\ncomputer-way studio offline\n");
    assert!(!away || !scene.contains("\nworkspace studio."), "{scene}");
    away
}

#[test]
fn a_computer_lost_while_in_front_lets_the_user_go_on_elsewhere_and_takes_nothing_typed() {
    let pair = Pair::new();
    let mut app = both(&pair);
    for way in ["number", "button search", "workspace local.Atlas"] {
        app.back_to("studio.Orbit");
        works_in(&mut app, &pair, "studio.Orbit", "1", "before");
        pair.run(&["bridge", "disconnect", "studio"]);
        until(|| offline(&mut app));
        assert!(app.scene().contains("active-computer studio ") && app.scene().contains("\npane 1 "), "{}", app.scene());
        app.ask("commit LOST");
        match way {
            "number" => app.back_to("local.Atlas"),
            _ => app.click(way),
        }
        if way == "button search" {
            see(&mut app, "picker card ");
            app.ask("commit this atlas");
            app.pick("Atlas");
        }
        works_in(&mut app, &pair, "local.Atlas", "2", "elsewhere");
        pair.run(&["bridge", "connect", "studio"]);
        until(|| !offline(&mut app) && app.row("studio.Orbit").is_some());
    }
    for id in ["1", "2"] {
        assert!(!pair.there.ok(&["read", id]).contains("LOST") && !pair.here.ok(&["read", id]).contains("LOST"));
    }
}

#[test]
fn an_agent_that_waits_here_can_be_answered_while_the_computer_in_front_is_lost() {
    let pair = Pair::new();
    let mut app = both(&pair);
    let agent = r"printf '\033]7501;state=working:app=codex\007'; read x; printf '\033]7501;state=blocked:kind=question:app=codex\007'; exec cat";
    let out = pair.here.command(&["open", "--", "sh", "-c", agent]).current_dir(pair.here.0.join("Atlas")).output().unwrap();
    assert!(out.status.success());
    until(|| app.row("local.Atlas").is_some_and(|row| row.state == "working"));
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "before");
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| offline(&mut app));
    pair.here.ok(&["write", "3", "\r"]);
    until(|| app.ask("badge").trim() == "ok 1");
    app.ask("show-waiting-agent");
    see(&mut app, "active-computer local ");
    see(&mut app, "\npane 3 ");
    app.ask("commit answered");
    until(|| pair.here.ok(&["read", "3"]).contains("answered"));
}

#[test]
fn a_computer_that_comes_back_while_in_front_goes_on_where_it_was() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("studio.Atlas");
    works_in(&mut app, &pair, "studio.Atlas", "2", "before");
    // The route breaks; nobody disconnected it.
    let journal = pair.here.0.join("connections");
    let pid = std::fs::read_to_string(&journal).unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-KILL", &pid]).status().unwrap().success());
    until(|| std::fs::read_to_string(&journal).unwrap().lines().count() == 2 && app.scene().contains("bridge studio 0 0 0 0 online"));
    works_in(&mut app, &pair, "studio.Atlas", "2", "-after");
    assert!(pair.there.ok(&["read", "2"]).contains("before-after"), "{}", pair.there.ok(&["read", "2"]));
    // Disconnected by hand and connected again, in the menu of the computers.
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| offline(&mut app));
    choose_computer(&mut app, "studio");
    until(|| !offline(&mut app) && app.scene().contains("bridge studio 0 0 0 0 online"));
    works_in(&mut app, &pair, "studio.Atlas", "2", "-again");
}

/// Holds every way to studio that is begun from now on, until the file told
/// here is there.
fn hold_the_next(pair: &Pair) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let (ssh, next, gate) = (pair.here.0.join("ssh"), pair.here.0.join("ssh.next"), pair.here.0.join("proceed"));
    let waits = format!("until test -f '{}'; do sleep 0.02; done\nexec /usr/bin", gate.display());
    std::fs::write(&next, std::fs::read_to_string(&ssh).unwrap().replace("exec /usr/bin", &waits)).unwrap();
    std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o700)).unwrap();
    crate::stand_ins::ready_to_run(&next);
    std::fs::rename(next, ssh).unwrap();
    gate
}

/// Breaks the way to studio, which nobody disconnected, and holds the next
/// one up until the file told here is there. Returns once the window knows.
#[track_caller]
pub(super) fn cut_off(app: &mut App, pair: &Pair) -> std::path::PathBuf {
    let gate = hold_the_next(pair);
    pause_bridge(pair).disconnect();
    until(|| app.way("studio") == "retrying");
    gate
}

/// What was only being read there as the line was lost is read by itself once
/// the computer is back, where it was asked for and without another press. A
/// save is never sent again.
#[test]
fn what_a_lost_line_cut_off_is_read_by_itself_once_its_computer_is_back() {
    let pair = Pair::new();
    let orbit = pair.there.0.join("Orbit");
    let readme = orbit.join("README.md");
    std::fs::create_dir_all(&orbit).unwrap();
    std::fs::write(&readme, "# Orbit\n").unwrap();
    std::fs::write(orbit.join("notes.txt"), "notes\n").unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["add", "-A"], &["commit", "-q", "-m", "Begun"]] {
        super::list::git(&pair.there, "Orbit", args);
    }
    std::fs::create_dir(orbit.join("art")).unwrap();
    std::fs::write(orbit.join("art/one.png"), super::talking::png(8, 8)).unwrap();
    std::fs::write(orbit.join("art/two.png"), super::talking::png(9, 9)).unwrap();
    // Not all of it is UTF-8: it is read a part at a time.
    std::fs::write(orbit.join("old.txt"), [&b"a line of an old file\n".repeat(20)[..], b"\xff\n"].concat()).unwrap();
    let mut app = both(&pair);
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    app.show_files("file README.md");

    // A file on its way. Until its computer is there it can be asked for with
    // a press, as before.
    let back = hold_the_next(&pair);
    let line = pause_bridge(&pair);
    app.click("explorer-file README.md");
    see(&mut app, "\nfile-opening README.md ");
    app.ask("commit Early ");
    line.disconnect();
    see(&mut app, "\nfile refresh ");
    std::fs::write(&back, "").unwrap();
    see(&mut app, "\nfile-tab README.md ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Early # Orbit"), "{}", app.scene());

    // A save. The next file is read on the next line, which would have
    // brought it.
    let line = pause_bridge(&pair);
    app.ask("key down 1 100000 73 73 53");
    see(&mut app, "\nfiles-busy\n");
    line.disconnect();
    see(&mut app, "\nfiles-error Unknown\n");
    app.click("explorer-file notes.txt");
    see(&mut app, "\nfile-tab notes.txt ");
    assert_eq!(std::fs::read_to_string(&readme).unwrap(), "# Orbit\n");
    assert!(app.scene().lines().any(|line| line.starts_with("file-tab README.md ") && line.ends_with(" false true")), "{}", app.scene());

    // The picture beside the one in front.
    let seen = |app: &mut App, at: &str| until(|| app.scene().lines().any(|line| line.starts_with("files seen picture ") && line.contains(at)));
    app.click("explorer-folder art");
    app.click("explorer-file art/one.png");
    seen(&mut app, " 1/2 ");
    let line = pause_bridge(&pair);
    app.click("file following");
    line.disconnect();
    seen(&mut app, " 2/2 ");

    // A long text, which is looked at every few seconds: what is said of it
    // while its computer is away goes when that is back.
    app.click("explorer-file old.txt");
    see(&mut app, "\nfiles seen big ");
    std::fs::remove_file(&back).unwrap();
    pause_bridge(&pair).disconnect();
    see(&mut app, "\nfiles-error Offline\n");
    std::fs::write(&back, "").unwrap();
    until(|| {
        let scene = app.scene();
        scene.contains("\nfiles seen big ") && !scene.contains("\nfiles-error ")
    });

    // The page of a commit, which nothing that happens there reads again.
    app.click("button changes");
    see(&mut app, "\nship-commit 0 ");
    let line = pause_bridge(&pair);
    app.click("ship-commit 0");
    line.disconnect();
    until(|| app.scene().lines().any(|line| line.starts_with("change head ") && line.contains(" notes.txt ")));
}

/// A press while the way to a computer is renewed did nothing and said
/// nothing, and a moment later its rows were gone from under the pointer.
#[test]
fn a_press_on_a_row_of_a_computer_whose_way_is_being_renewed_goes_there_once_it_answers() {
    let pair = Pair::new();
    let mut app = both(&pair);
    let agent = agent_in(&pair.there, "Orbit", &[("blocked:kind=question", "Which port?", "Fix the list")]);
    let row = format!("agent studio.{agent}");
    until(|| app.scene().contains(&format!("\n{row} ")) && app.ask("badge").trim() == "ok 1");
    // By its number, by the key that leads to who waits, and by the row of
    // that agent.
    for (way, id) in [("number", "1"), ("waiting", agent.as_str()), ("agent", agent.as_str())] {
        app.back_to("local.Atlas");
        works_in(&mut app, &pair, "local.Atlas", "2", "here");
        // Its rows stay where they were, and what waits there is counted.
        let before = (rows(&mut app), app.ask("badge"));
        let gate = cut_off(&mut app, &pair);
        assert_eq!((rows(&mut app), app.ask("badge")), before);
        match way {
            "number" => {
                let at = before.0.iter().position(|name| name == "studio.Orbit").unwrap();
                drop(app.ask(&format!("command {}", 27 + at)));
            }
            "agent" => app.click(&row),
            _ => drop(app.ask("show-waiting-agent")),
        }
        see(&mut app, " Connecting to studio…\n");
        assert!(app.scene().contains("active-computer local "), "{way}: {}", app.scene());
        std::fs::write(&gate, []).unwrap();
        see(&mut app, "active-computer studio ");
        until(|| app.scene().contains(&format!("\npane {id} ")) && !app.scene().contains("\nopening "));
        until(|| app.way("studio") == "online");
        std::fs::remove_file(gate).unwrap();
        // The next cut is that of the way there is now.
        let journal = pair.here.0.join("connections");
        let ways = std::fs::read_to_string(&journal).unwrap();
        std::fs::write(journal, format!("{}\n", ways.lines().last().unwrap())).unwrap();
    }
}

/// The first thing pressed once a laptop wakes is often what the system tells
/// of an agent there, or of a row: the window came forward and showed nothing.
#[test]
fn a_notification_pressed_while_the_way_to_its_computer_is_being_renewed_leads_there_once_it_answers() {
    for asks in [true, false] {
        let pair = Pair::new();
        let there = terminal_in(&pair.there, "Orbit", "Shell");
        let agent = agent_in(&pair.there, "Orbit", &[("working", "Reading", "Fix the list"), ("blocked:kind=question", "Which port?", "Fix the list")]);
        // What is in front there is none of the two.
        let front = terminal_in(&pair.there, "Atlas", "Front");
        pair.there.ok(&["focus", &front]);
        let beside = terminal_in(&pair.here, "Atlas", "Notes");
        let mut app = super::own_window::main_window(&pair.here, &beside);
        app.ask("notify-auth granted");
        until(|| app.row("studio.Atlas").is_some());
        app.back_to("studio.Atlas");
        see(&mut app, "active-computer studio ");
        see(&mut app, &format!("\npane {front} "));
        app.ask("focus out");
        // An agent asks there, or its computer tells something of a Terminal.
        let (said, id) = if asks { ("Which port?", &agent) } else { ("Built in 4 s", &there) };
        if asks {
            pair.there.ok(&["write", &agent, "\r"]);
        } else {
            let row = super::own_window::listed(&pair.there, "Orbit", "id");
            pair.there.ok(&["list", "notify", "checks", "Built", said, &row, &there, "", "built"]);
        }
        until(|| app.ask("notifications").contains(said));
        let posted = app.ask("notifications").trim_start_matches("ok ").replace("\\n", "\n");
        let token = posted.lines().find(|line| line.contains(said)).and_then(|line| line.split('\t').nth(1)).unwrap().to_owned();
        app.ask("focus in");
        app.back_to("local.Atlas");
        works_in(&mut app, &pair, "local.Atlas", &beside, "here");
        let gate = cut_off(&mut app, &pair);
        app.ask(&format!("notify-click {token}"));
        see(&mut app, " Connecting to studio…\n");
        std::fs::write(gate, []).unwrap();
        see(&mut app, "active-computer studio ");
        see(&mut app, &format!("\npane {id} "));
        until(|| !app.scene().contains("\nopening "));
    }
}

/// The same on the computer in front: another row of it, or what its bell
/// tells of another.
#[test]
fn a_press_counts_as_well_while_the_computer_in_front_is_the_one_that_comes_back() {
    for bell in [false, true] {
        let pair = Pair::new();
        let mut app = both(&pair);
        app.back_to("studio.Atlas");
        works_in(&mut app, &pair, "studio.Atlas", "2", "before");
        if bell {
            let row = super::own_window::listed(&pair.there, "Orbit", "id");
            pair.there.ok(&["list", "notify", "checks", "Built", "Built in 4 s", &row, "1", "", "built"]);
            until(|| app.scene().lines().any(|line| line.starts_with("button bell ") && line.ends_with(" 1")));
        }
        let gate = cut_off(&mut app, &pair);
        if bell {
            app.click("button bell");
            see(&mut app, "\nbell-row 0 ");
            app.click("bell-row 0");
        } else {
            app.back_to("studio.Orbit");
        }
        see(&mut app, " Connecting to studio…\n");
        std::fs::write(gate, []).unwrap();
        works_in(&mut app, &pair, "studio.Orbit", "1", "after");
        assert!(!app.scene().contains("\nopening "), "{}", app.scene());
    }
}

#[test]
fn a_press_kept_for_a_computer_is_taken_back_by_the_next_and_by_escape() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "here");
    let gate = cut_off(&mut app, &pair);
    app.back_to("studio.Orbit");
    see(&mut app, " Connecting to studio…\n");
    app.back_to("local.Orbit");
    works_in(&mut app, &pair, "local.Orbit", "1", "instead");
    assert!(!app.scene().contains("\nopening "), "{}", app.scene());
    app.back_to("studio.Orbit");
    see(&mut app, " Connecting to studio…\n");
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("\nopening "), "{}", app.scene());
    // The computer that answers again changes nothing of that.
    std::fs::write(gate, []).unwrap();
    until(|| app.way("studio") == "online");
    std::thread::sleep(std::time::Duration::from_millis(300));
    works_in(&mut app, &pair, "local.Orbit", "1", "still-here");
}

/// One that is let go of is no longer waited for. The window says so, with
/// the way to try it again, and its projects leave the list.
#[test]
fn a_press_kept_for_a_computer_that_is_disconnected_meanwhile_says_so() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "here");
    let gate = cut_off(&mut app, &pair);
    app.back_to("studio.Orbit");
    see(&mut app, " Connecting to studio…\n");
    pair.run(&["bridge", "disconnect", "studio"]);
    see(&mut app, " studio is not connected.\n");
    until(|| offline(&mut app));
    let mut here = rows(&mut app);
    here.sort();
    assert_eq!(here, ["local.Atlas", "local.Orbit"]);
    // Pressed again it goes where the press before was meant to.
    std::fs::write(gate, []).unwrap();
    app.click("button opening-again");
    works_in(&mut app, &pair, "studio.Orbit", "1", "there");
    assert!(!app.scene().contains("\nbutton opening-again "), "{}", app.scene());
}

/// Escape puts the words away, and one is where one was.
#[test]
fn what_is_said_of_a_computer_that_was_not_reached_goes_with_escape() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "here");
    let _gate = cut_off(&mut app, &pair);
    app.back_to("studio.Orbit");
    see(&mut app, " Connecting to studio…\n");
    pair.run(&["bridge", "disconnect", "studio"]);
    see(&mut app, "\nbutton opening-again ");
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("\nopening ") && !app.scene().contains("\nbutton opening-again "), "{}", app.scene());
    works_in(&mut app, &pair, "local.Atlas", "2", "still-here");
}

/// This one has a name of its own in what the window says, and none that only
/// Moonship knows.
#[test]
fn a_press_that_waits_for_this_computer_calls_it_what_a_person_does() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("studio.Atlas");
    works_in(&mut app, &pair, "studio.Atlas", "2", "there");
    pair.here.ok(&["shutdown"]);
    until(|| app.row("local.Atlas").is_none());
    choose_computer(&mut app, THIS);
    let mut waits = Vec::new();
    until(|| {
        let scene = app.scene();
        waits.extend(scene.lines().find_map(|line| line.strip_prefix("opening connecting ")?.splitn(5, ' ').nth(4)).map(str::to_owned));
        scene.contains("active-computer local ") && scene.contains("\npane ") && !scene.contains("\nopening ")
    });
    waits.dedup();
    let here = if cfg!(target_os = "macos") { "Connecting to this Mac…" } else { "Connecting to this computer…" };
    assert_eq!(waits.first().map(String::as_str), Some(here), "{waits:?}");
    assert!(waits.iter().all(|says| [here, "Reading the projects…"].contains(&says.as_str())), "{waits:?}");
}

/// Under another Keeper the number a row had is another Terminal's.
#[test]
fn a_press_kept_for_a_computer_that_began_anew_goes_to_the_workspace_and_not_to_the_number() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "here");
    let gate = cut_off(&mut app, &pair);
    app.back_to("studio.Orbit");
    see(&mut app, " Connecting to studio…\n");
    super::keeper_ended::goes_down(&pair.there);
    assert_eq!(terminal_in(&pair.there, "Atlas", "Another shell"), "1");
    std::fs::write(gate, []).unwrap();
    see(&mut app, "active-computer studio ");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
}

#[test]
fn what_a_lost_computer_last_showed_stays_until_it_answers_again() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "said last");
    // How many pixels of the first lines are not the background.
    let words = |app: &mut App| {
        let picture = pair.here.0.join("seen.png");
        app.ask(&format!("frame {}", picture.display()));
        let (width, _, rgba) = ::desktop::png::read(&picture).unwrap();
        let [x, y, w, h] = rect_of(&app.scene(), "pane 1 ").map(|n| n as usize);
        let at = |x: usize, y: usize| &rgba[(y * width + x) * 4..][..3];
        let ground = at(x + w - 8, y + h / 2).to_vec();
        (y..y + h / 4).flat_map(|y| (x..x + w).map(move |x| (x, y))).filter(|&(x, y)| at(x, y) != ground).count()
    };
    let before = words(&mut app);
    assert!(before > 100, "{before}");
    pair.run(&["bridge", "disconnect", "studio"]);
    // For a moment it may say that it tries again.
    see(&mut app, " studio is not connected\n");
    let after = words(&mut app);
    // All but the cursor.
    assert!(after * 2 > before, "{after} of {before} pixels are left");
    maybe_save_frame(&mut app, &pair.here.0, "link-lost");
    // Nothing typed there goes anywhere, and the word leads back.
    app.ask("commit LOST");
    app.click("button connect");
    until(|| !app.scene().contains("\nlink ") && app.scene().contains("bridge studio 0 0 0 0 online"));
    works_in(&mut app, &pair, "studio.Orbit", "1", "goes on");
    let text = pair.there.ok(&["read", "1"]);
    assert!(text.contains("said last") && !text.contains("LOST"), "{text}");
}

/// A press that came after the way broke and before the list of computers
/// told of it was for nothing: the window said for twenty seconds that it
/// connects, and then that it could not.
#[test]
fn a_press_before_the_list_tells_that_the_way_broke_connects_the_computer_again() {
    let pair = Pair::new();
    let (mut app, list) = both_and_list(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "before");
    list.hold();
    pair.run(&["bridge", "disconnect", "studio"]);
    see(&mut app, " studio does not answer. Retrying…\n");
    assert_eq!(app.way("studio"), "online", "{}", app.scene());
    app.click("button connect");
    list.release();
    until(|| !app.scene().contains("\nlink ") && app.scene().contains("bridge studio 0 0 0 0 online"));
    works_in(&mut app, &pair, "studio.Orbit", "1", "goes on");
}

/// Its link is whole, and only its Core says nothing: that looked as if
/// nothing were the matter.
#[test]
fn a_computer_whose_core_hangs_is_said_not_to_answer_and_what_was_typed_there_arrives_once() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "before");
    let core = std::fs::read_to_string(pair.there.0.join("r/core.pid")).unwrap();
    let kill = |signal: &str| assert!(std::process::Command::new("kill").args([signal, core.trim()]).status().unwrap().success());
    kill("-STOP");
    app.ask("commit typed-meanwhile");
    see(&mut app, " studio does not answer. Retrying…\n");
    kill("-CONT");
    until(|| !app.scene().contains("\nlink ") && pair.there.ok(&["read", "1"]).contains("typed-meanwhile"));
    works_in(&mut app, &pair, "studio.Orbit", "1", "goes on");
    let text = pair.there.ok(&["read", "1"]);
    assert_eq!(text.matches("typed-meanwhile").count(), 1, "{text}");
}

/// Who lets go of the computer after such a press waits for it no more: the
/// next look at the list would have connected it again.
#[test]
fn a_computer_that_is_disconnected_after_such_a_press_is_left_alone() {
    let pair = Pair::new();
    let (mut app, list) = both_and_list(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "before");
    list.hold();
    pair.run(&["bridge", "disconnect", "studio"]);
    see(&mut app, " studio does not answer. Retrying…\n");
    app.click("button connect");
    app.ask("computers");
    see(&mut app, "\ncomputers-more studio ");
    app.click("computers-more studio");
    app.choose("Disconnect");
    list.release();
    until(|| offline(&mut app));
    // The look that told of it is over once the next one begins.
    list.hold();
    let wanted = std::fs::read_to_string(pair.here.0.join("config/bridges/.studio.link")).unwrap();
    assert!(offline(&mut app) && wanted.trim() == "disconnected", "{wanted}{}", app.scene());
    list.release();
}

/// The word went as soon as the list was told again, up to half a second
/// before the Terminal took keys: what was typed by then was for nobody.
#[test]
fn a_lost_computer_is_said_to_be_away_until_its_terminal_takes_keys_again() {
    let (pair, held) = Pair::holding();
    let mut app = both(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "said last");
    pair.run(&["bridge", "disconnect", "studio"]);
    see(&mut app, " studio is not connected\n");
    terminal_in(&pair.there, "Orbit", "Opened meanwhile");
    held.hold(&["screen"]);
    app.click("button connect");
    until(|| app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" Opened meanwhile")));
    app.still();
    let scene = app.scene();
    assert!(scene.contains(" studio does not answer. Retrying…\n") && scene.contains("\nbridge studio 0 0 0 0 syncing\n"), "{scene}");
    held.release(&["screen"]);
    until(|| !app.scene().contains("\nlink "));
    app.ask("commit typed-once-it-is-back");
    until(|| pair.there.ok(&["read", "1"]).contains("typed-once-it-is-back"));
}

/// The word that a computer does not answer lay over the foot of the work:
/// in a chat that is its field, with the model, the mode and Send.
#[test]
fn a_chat_says_over_its_field_that_its_computer_is_gone_and_nothing_lies_over_what_is_written() {
    let pair = Pair::new();
    super::talking::play(&pair.there, r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue"],"form":"chat","options":[{"id":"model","name":"Model","shown":"Opus 5.6","value":"opus","choices":[{"id":"opus","name":"Opus 5.6"}]}]}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Make it faster","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-8000,"ms":6000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"It is faster."}]}
"#);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntalk-said i1 ");
    app.ask("focus in");
    app.ask("commit Words of mine");
    pair.run(&["bridge", "disconnect", "studio"]);
    for size in ["1280 800", "620 700"] {
        app.ask(&format!("resize {size}"));
        until(|| app.scene().lines().any(|line| line.starts_with("talk-notice ") && line.ends_with(" lost | studio is not connected.")));
        app.still();
        let scene = app.scene();
        assert!(!scene.contains("\nlink ") && !scene.contains("\nbutton connect "), "{scene}");
        assert!(scene.contains("\ntalk-dock reach ") && scene.contains(" Connect\n"), "{scene}");
        let (notice, button, send) = (rect_of(&scene, "talk-notice 1 "), rect_of(&scene, "talk-dock reach "), rect_of(&scene, "talk-dock send "));
        assert!(button[1] >= notice[1] && button[1] + button[3] <= notice[1] + notice[3] && notice[1] + notice[3] < send[1], "{size}: {notice:?} {button:?} {send:?}");
    }
    // A page over the chat hides its line: there the word is at the foot.
    app.ask("command 81");
    see(&mut app, "\nbutton connect ");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nbutton connect ") && app.scene().contains("\ntalk-dock reach "));
    app.click("talk-dock reach");
    until(|| app.scene().contains("bridge studio 0 0 0 0 online") && !app.scene().contains("\ntalk-notice "));
    assert_eq!(super::talking::composer(&mut app), "Words of mine");
}

#[test]
fn a_computer_nobody_asked_for_is_not_dialed_and_the_menu_of_the_computers_connects_to_one_alone() {
    let pair = Pair::new();
    pair.run(&["bridge", "disconnect", "studio"]);
    pair.here.ok(&["bridge", "add", "spare", "different"]);
    terminal_in(&pair.here, "Orbit", "Shell");
    let path = pair.there.0.join("Atlas");
    std::fs::create_dir_all(&path).unwrap();
    pair.there.ok(&["projects", "add", path.to_str().unwrap()]);
    let dialed = || std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().count();
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| offline(&mut app) && app.row("local.Orbit").is_some());
    // To look at the menu they are all in is not to ask for one.
    app.still();
    let menu = app.menu_from("button computers");
    assert_eq!(menu[..3], [THIS, "spare", "studio"], "{menu:?}");
    assert_eq!(app.scene().lines().filter(|line| line.starts_with("menu-row ") && line.ends_with(" | Not connected")).count(), 2, "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(dialed(), 1);
    choose_computer(&mut app, "studio");
    until(|| !offline(&mut app) && app.row("studio.Atlas").is_some());
    see(&mut app, "active-computer studio ");
    assert_eq!(dialed(), 2);
    assert!(pair.here.ok(&["bridge", "status", "spare"]).contains("offline"));
    // To look at it opens nothing on it.
    assert!(!pair.there.ok(&["layout"]).contains("tab "));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn the_list_put_away_comes_back_while_the_computer_in_front_is_lost() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "before");
    app.ask("command 26"); // Sidebar
    until(|| rows(&mut app).is_empty());
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.scene().contains("bridge studio 0 0 0 0 offline"));
    app.click("button sidebar");
    until(|| offline(&mut app) && app.row("local.Orbit").is_some());
    app.back_to("local.Orbit");
    works_in(&mut app, &pair, "local.Orbit", "1", "still-local");
}

#[test]
fn a_computer_with_nothing_on_it_gets_its_first_folder_once_it_is_in_front() {
    let pair = Pair::new();
    terminal_in(&pair.there, "Orbit", "Shell");
    std::fs::create_dir(pair.here.0.join("Atlas")).unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    assert!(app.row("local.Orbit").is_none());
    choose_computer(&mut app, THIS);
    see(&mut app, "active-computer local ");
    app.ask("command 69"); // Open Folder…
    see(&mut app, "folders local ");
    app.pick("Atlas");
    until(|| app.scene().lines().any(|line| line.starts_with("folders local ") && line.ends_with("/Atlas")));
    app.click("button pick-done");
    // It is on the page, and a project once its button is pressed.
    until(|| page_of(&mut app).as_deref() == Some("Atlas") && start_says(&mut app) == "Add & Start");
    assert!(app.row("local.Atlas").is_none(), "{}", app.scene());
    // No agent is on it: what starts there is a Terminal.
    send_key(&mut app, 0x24, 0);
    until(|| app.row("local.Atlas").is_some_and(|row| row.front && row.terminal == "1"));
    assert_terminal_folder(&pair.here, "1", "Atlas");
    works_in(&mut app, &pair, "local.Atlas", "1", "local-shell");
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "there-again");
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), 1);
}

/// The name of a project of another computer leads to what is open of it
/// there, and to its page where nothing is, as its "+" does, connecting first
/// where it has to; and nothing starts on either. "Open" in the menu of its
/// row goes back to its last tab, and to the page where none is open.
#[test]
fn a_project_of_another_computer_opens_there_and_starts_nothing() {
    let pair = Pair::new();
    let mut app = both(&pair);
    std::fs::create_dir(pair.there.0.join("Comet")).unwrap();
    pair.there.ok(&["projects", "add", pair.there.0.join("Comet").to_str().unwrap()]);
    until(|| app.row("studio.Comet").is_some());
    let page = |app: &mut App, project: &str| {
        until(|| page_of(app).as_deref() == Some(project));
        assert!(app.scene().contains("active-computer studio "), "{}", app.scene());
        for host in [&pair.here, &pair.there] {
            assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
        }
    };
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "here");
    app.click("workspace studio.Atlas");
    works_in(&mut app, &pair, "studio.Atlas", "2", "over-there");
    for (row, project) in [("workspace studio.Comet", "Comet"), ("project-new studio.Atlas", "Atlas")] {
        app.back_to("local.Atlas");
        works_in(&mut app, &pair, "local.Atlas", "2", "back");
        app.click(row);
        page(&mut app, project);
    }
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "again");
    app.menu_of("workspace studio.Comet");
    app.choose("Open");
    page(&mut app, "Comet");
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "and-again");
    app.menu_of("workspace studio.Orbit");
    app.choose("Open");
    works_in(&mut app, &pair, "studio.Orbit", "1", "there");
    // While its way is renewed, it opens once that is there.
    let gate = cut_off(&mut app, &pair);
    app.click("workspace studio.Comet");
    see(&mut app, " Connecting to studio…\n");
    std::fs::write(gate, []).unwrap();
    page(&mut app, "Comet");
}

#[test]
fn a_computer_whose_terminals_were_all_ended_comes_back_as_it_is_chosen_and_its_tabs_with_it() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "before");
    pair.here.ok(&["shutdown"]);
    until(|| app.row("local.Orbit").is_none());
    choose_computer(&mut app, THIS);
    // As when Moonship opens on it.
    until(|| pair.here.ok(&["layout"]).matches("tab ").count() == 2);
    until(|| app.row("local.Orbit").is_some_and(|row| row.terminal == "1"));
    see(&mut app, "active-computer local ");
    for id in ["1", "2"] {
        pair.here.ok(&["close", id]);
    }
    until(|| app.row("local.Orbit").is_some_and(|row| row.terminal == "0"));
    // No tab of it is open: its page, and a shell once one is asked for.
    app.back_to("local.Orbit");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    assert!(!pair.here.ok(&["layout"]).contains("tab "));
    app.menu_of("workspace local.Orbit");
    app.choose("New Tab");
    until(|| pair.here.ok(&["layout"]).matches("tab ").count() == 1);
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), 2);
}

#[test]
fn the_first_keys_after_a_row_of_another_computer_wait_for_its_screen() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        std::fs::create_dir(host.0.join("Orbit")).unwrap();
        let out = host.command(&["open", "--", "sh", "-c", "stty raw -echo; echo ready; exec cat"]).current_dir(host.0.join("Orbit")).output().unwrap();
        assert!(out.status.success());
        until(|| host.ok(&["read", "1"]).contains("ready"));
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.row("studio.Orbit").is_some());
    // Stop just the stand-in's transport, so that the row is in front
    // before its first screen. A real round trip can take much longer.
    let paused = pause_bridge(&pair);
    app.back_to("studio.Orbit");
    see(&mut app, "bridge studio 0 0 0 0 syncing");
    app.ask("commit first-");
    app.ask("commit İkinci");
    drop(paused);
    until(|| pair.there.ok(&["read", "1"]).contains("first-İkinci"));
    app.ask("commit -last");
    until(|| pair.there.ok(&["read", "1"]).contains("first-İkinci-last"));
    assert_eq!(pair.there.ok(&["read", "1"]).matches("first-").count(), 1);
    assert!(!pair.here.ok(&["read", "1"]).contains("first-"));
}

/// That the answer in front was seen takes its time to another computer. A
/// Terminal that was brought to the front there meanwhile went from it again as
/// the word came, and what was typed next went to the agent.
#[test]
fn an_answer_seen_in_front_takes_the_front_from_nothing_asked_for_since() {
    // What this end says goes through a program that can be made to wait.
    let pair = Pair::through("/bin/sh -c 'echo $$ >> \"$HOME/said\"; exec cat' | ", "");
    let mut app = both(&pair);
    // The other end goes on telling meanwhile, as one that is only slow does.
    pair.there.ok(&["open", "--tab", "--", "sh", "-c", r"while :; do printf '\033]0;%s\007' $((i=i+1)); sleep 0.2; done"]);
    let agent = agent_in(&pair.there, "Atlas", &[("working", "Reading", "Fix the list"), ("done", "All fixed.", "Fix the list")]);
    see(&mut app, &format!("\nagent studio.{agent} "));
    app.click(&format!("agent studio.{agent}"));
    see(&mut app, &format!("\npane {agent} "));
    app.ask("focus in");
    until(|| pair.there.ok(&["layout"]).contains(&format!("\nfocus {agent}\n")));
    let says = std::fs::read_to_string(pair.here.0.join("said")).unwrap().lines().last().unwrap().to_owned();
    let signal = |how: &str| assert!(Command::new("/bin/kill").args([how, &says]).status().unwrap().success(), "{how}");
    signal("-STOP");
    pair.there.ok(&["write", &agent, "\r"]);
    see(&mut app, "| All fixed.\n");
    pair.there.ok(&["focus", "2"]);
    see(&mut app, "\npane 2 ");
    signal("-CONT");
    let layout = || pair.there.ok(&["layout"]);
    until(|| !layout().contains("\nunseen "));
    assert!(layout().contains("\nfocus 2\n"), "{}", layout());
    works_in(&mut app, &pair, "studio.Atlas", "2", "mine");
}

/// A computer of before does not know that word: an answer seen in front is
/// new no more there either.
#[test]
fn an_answer_seen_in_front_is_new_no_more_on_a_computer_of_before_too() {
    let pair = Pair::earlier("0.37");
    let mut app = both(&pair);
    let agent = agent_in(&pair.there, "Atlas", &[("working", "Reading", "Fix the list"), ("done", "All fixed.", "Fix the list"), ("done", "Fixed again.", "Fix the list")]);
    see(&mut app, &format!("\nagent studio.{agent} "));
    app.click(&format!("agent studio.{agent}"));
    see(&mut app, &format!("\npane {agent} "));
    app.ask("focus in");
    pair.there.ok(&["write", &agent, "\r"]);
    see(&mut app, "| All fixed.\n");
    until(|| !pair.there.ok(&["layout"]).contains("\nunseen "));
}

#[test]
fn a_task_for_a_computer_that_is_lost_can_be_written_and_starts_once_it_is_back() {
    let pair = Pair::new();
    github_fixture(&pair.there);
    let commit = ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-q", "--allow-empty", "-m", "First"];
    let out = Command::new("git").args(commit).current_dir(pair.there.0.join("Orbit")).env("HOME", &pair.there.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    terminal_in(&pair.here, "Atlas", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    // Its branch is known: the computer has told its projects.
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front && row.aside == "main") && app.row("local.Atlas").is_some());
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| offline(&mut app));
    // Which computer it is stands under the project's name.
    let lost = |app: &mut App| app.scene().lines().any(|line| line.starts_with("new-note failed ") && line.ends_with(" Not connected.")) && start_says(app) == "next Connect";
    for way in ["command 81", "button new-workspace"] {
        if way.starts_with("command") { app.ask(way); } else { app.click(way); }
        see(&mut app, "new-workspace page ");
        assert!(lost(&mut app) && app.scene().lines().any(|line| line.starts_with("chip computer ") && line.ends_with(" studio")), "{}", app.scene());
        send_key(&mut app, 0x35, 0);
        assert!(!app.scene().contains("new-workspace page "));
    }
    app.ask("command 81");
    app.ask("commit Fix the paste");
    // What comes before a start is to connect: Return does that, and what was
    // written waits for it.
    send_key(&mut app, 0x24, 0);
    assert!(app.scene().contains("new-workspace page ") && pair.there.ok(&["projects", "list"]).matches(r#""task""#).count() == 0, "{}", app.scene());
    until(|| start_says(&mut app) == "Start" && app.scene().lines().any(|line| line.starts_with("new-place folder ") && line.ends_with(" holds Project Folder | On main, in Orbit’s own files on studio")));
    send_key(&mut app, 0x24, 0);
    until(|| app.row("studio.Fix_the_paste").is_some_and(|row| row.front));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
}

/// One that was disconnected is in the list no more, and its projects are in
/// that of New Work all the same: choosing one leads to its connection, also in
/// the next window, which has never heard that computer.
#[test]
fn new_work_can_begin_in_a_project_of_a_computer_that_was_disconnected() {
    let pair = Pair::new();
    let mut app = both(&pair);
    terminal_in(&pair.there, "Lantern", "Far shell");
    until(|| app.row("studio.Lantern").is_some());
    pair.run(&["bridge", "disconnect", "studio"]);
    let off = |app: &mut App| {
        starting::new_card(app);
        starting::open_list(app);
        starting::list_rows(app).iter().any(|row| row.starts_with("Lantern | studio") && row.ends_with("Not connected"))
    };
    until(|| app.row("studio.Lantern").is_none());
    assert!(off(&mut app), "{}", app.scene());
    drop(app);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Atlas").is_some());
    assert!(app.row("studio.Lantern").is_none() && off(&mut app), "{}", app.scene());
    starting::press_row(&mut app, "Lantern");
    until(|| page_of(&mut app).as_deref() == Some("Lantern") && start_says(&mut app) == "next Connect");
    app.ask("commit Light it");
    app.ask(starting::RETURN);
    until(|| app.row("studio.Lantern").is_some() && start_says(&mut app).starts_with("Start"));
    assert_eq!(starting::words(&mut app), "Light it");
}

#[test]
fn a_name_whose_field_goes_out_of_sight_is_kept_and_takes_no_more_keys() {
    let pair = Pair::new();
    // The rows in sight of its low window are the list's alone (0.30).
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    std::fs::write(pair.here.0.join("config/settings"), "sidebar-rows = none\n").unwrap();
    let mut app = both(&pair);
    for host in [&pair.here, &pair.there] {
        for _ in 3..=6 {
            terminal_in(host, "Orbit", "Another shell");
        }
        host.ok(&["focus", "1"]);
    }
    let hide = |app: &mut App, name: &str| {
        app.ask("resize 1800 900");
        until(|| app.scene().contains("\npane 1 ") && app.scene().contains("\ntab 6 "));
        app.right_click("tab 6");
        app.choose("Rename…");
        see(app, "\nrename card ");
        app.ask(&format!("commit {name}"));
        // Its tab goes behind the dots, and the field with it.
        app.ask("resize 700 500");
        until(|| !app.scene().contains("\nrename card ") && !app.scene().contains("\ntab 6 "));
    };
    let called = |app: &mut App, name: &str| {
        app.ask("resize 1800 900");
        until(|| app.scene().lines().any(|line| line.starts_with("tab 6 ") && line.ends_with(&format!(" {name}"))));
    };
    hide(&mut app, "Logs");
    app.ask("commit for-the-shell");
    until(|| pair.here.ok(&["read", "1"]).contains("for-the-shell"));
    called(&mut app, "Logs");
    // The Terminal of the same number on another computer keeps its own.
    hide(&mut app, "Server");
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "over-there");
    called(&mut app, "Another shell");
    app.back_to("local.Orbit");
    see(&mut app, "active-computer local ");
    called(&mut app, "Server");
}

/// The computers in the computer button's menu, and one of them chosen.
#[track_caller]
pub(super) fn choose_computer(app: &mut App, name: &str) {
    // The button is as wide as the name of the computer in front.
    app.still();
    let menu = app.menu_from("button computers");
    assert!(menu.iter().any(|item| item == name), "no {name} in {menu:?}");
    app.choose(name);
}

pub(super) const THIS: &str = if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" };

/// What is written on the page new work is written on.
fn task_written(app: &mut App) -> String {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("new-words field ")).unwrap_or_else(|| panic!("no page for new work: {scene}"));
    line.split_once(" text ").unwrap().1.to_owned()
}

/// The page new work is written on is of one computer: once another is
/// chosen it is gone, so that Return starts nothing on the one left. Its
/// words wait there for their project, and are not on the page of the
/// project of the same path here; from there the heading takes them along.
#[test]
fn new_work_half_written_waits_with_its_computer_and_the_heading_takes_it_to_another() {
    let pair = Pair::new();
    // One path that is a project on both computers, called apart there.
    let folder = pair.here.0.join("Both");
    std::fs::create_dir_all(&folder).unwrap();
    for host in [&pair.here, &pair.there] {
        let out = host.command(&["open", "--", "cat"]).current_dir(&folder).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    pair.there.ok(&["projects", "settings", folder.to_str().unwrap(), "name", "Both there"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Both").is_some_and(|row| row.front) && app.row("studio.Both_there").is_some());
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Fix the paste");
    choose_computer(&mut app, "studio");
    see(&mut app, "active-computer studio ");
    assert!(!app.scene().contains("new-workspace page "), "{}", app.scene());
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    assert_eq!(task_written(&mut app), "");
    app.ask("commit Read the log");
    choose_computer(&mut app, THIS);
    see(&mut app, "active-computer local ");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    assert_eq!(task_written(&mut app), "Fix the paste");
    // The same project of the other computer, chosen in the heading: the
    // words go along, and start there.
    super::starting::take(&mut app, "Both there");
    until(|| page_of(&mut app).as_deref() == Some("Both there") && app.scene().lines().any(|line| line.starts_with("chip computer ") && line.ends_with(" studio")));
    assert_eq!(task_written(&mut app), "Fix the paste");
    until(|| start_says(&mut app) == "Start");
    send_key(&mut app, 0x24, 0);
    until(|| app.row("studio.Fix_the_paste").is_some_and(|row| row.front));
    assert!(!pair.here.ok(&["projects", "list"]).contains("Fix the paste"));
    // What was written there before waits, and comes back now.
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    assert_eq!(task_written(&mut app), "Read the log");
}

/// The page of new work names its project first: a computer with a long name
/// stands under it, is cut in a narrow window, and takes none of its room.
#[test]
fn a_projects_name_stands_whole_in_a_narrow_heading_beside_a_computer_with_a_long_one() {
    let pair = Pair::new();
    let far = "studio-in-the-cellar-behind-the-old-kitchen-door";
    terminal_in(&pair.there, "Orbit", "There");
    pair.run(&["bridge", "add", far, "dev@studio"]);
    pair.run(&["bridge", "connect", far]);
    let mut app = App::start(&pair.here, &["--on", far, "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, &format!("\nworkspace {far}.Orbit "));
    app.ask("command 81");
    see(&mut app, "\nchip project ");
    let [_, _, wide, _] = app.place_of("chip project");
    app.ask("resize 620 700");
    until(|| app.place_of("new-lead page")[2] < 620);
    assert_eq!(app.place_of("chip project")[2], wide);
    // As much of the other as has room is said.
    let scene = app.scene();
    let said = scene.lines().find(|line| line.starts_with("chip computer ")).unwrap().rsplit(' ').next().unwrap();
    assert!(said.ends_with('…') && said.len() > 12 && far.starts_with(said.trim_end_matches('…')), "{said}");
}

/// A new action half typed waits with its project: the same folder on another
/// computer has its own, and one computer that does not answer keeps no
/// other's sheet waiting.
#[test]
fn an_action_not_added_yet_stays_with_its_computer_and_one_that_hangs_holds_up_no_other() {
    let pair = Pair::new();
    let folder = pair.here.0.join("Both");
    std::fs::create_dir_all(&folder).unwrap();
    for host in [&pair.here, &pair.there] {
        let out = host.command(&["open", "--", "cat"]).current_dir(&folder).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Dev", "pnpm dev"]);
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Both").is_some_and(|row| row.front) && app.row("studio.Both").is_some());
    let answered = |app: &mut App| until(|| app.scene().lines().any(|line| line.starts_with("actions-page sheet ") && !line.ends_with(" waiting")));
    let name = |app: &mut App| app.scene().lines().find(|line| line.starts_with("actions-field name ")).and_then(|line| line.rsplit(" | ").next()).unwrap_or_default().to_owned();
    let close = |app: &mut App| {
        app.click("actions-button close");
        until(|| !app.scene().contains("\nactions-page sheet "));
    };
    app.ask("command 212");
    answered(&mut app);
    app.click("actions-button new");
    until(|| name(&mut app).is_empty());
    app.ask("commit Serve");
    until(|| name(&mut app) == "Serve");
    close(&mut app);
    choose_computer(&mut app, "studio");
    see(&mut app, "active-computer studio ");
    app.ask("command 212");
    answered(&mut app);
    assert_eq!(name(&mut app), "Dev");
    close(&mut app);
    // Studio stops answering just as its sheet asks.
    let held = pause_bridge(&pair);
    app.ask("command 212");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-page sheet ") && line.ends_with(" waiting")));
    close(&mut app);
    choose_computer(&mut app, THIS);
    see(&mut app, "active-computer local ");
    app.ask("command 212");
    let asked = std::time::Instant::now();
    answered(&mut app);
    assert!(asked.elapsed() < std::time::Duration::from_secs(4), "it waited for studio: {:?}", asked.elapsed());
    until(|| name(&mut app) == "Serve");
    drop(held);
}

/// What `folder`'s action Serve runs: it says its address once `go` is
/// there.
fn serves(folder: &std::path::Path) {
    std::fs::write(folder.join("serve.sh"), "until [ -e go ]; do sleep 0.1; done\necho http://localhost:4321/\nsleep 600\n").unwrap();
}

/// Waits until the window looks for the address of this computer's action,
/// or has it: what its line of the scene ends with.
fn address(app: &mut App, says: &str) {
    until(|| app.scene().lines().any(|line| line.starts_with("actions.address local.") && line.ends_with(says)));
}

/// The address an action opens is the one its server says, never one named
/// in its command, which its Terminal shows first.
#[test]
fn an_action_opens_the_address_its_server_says_and_not_one_in_its_command() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Orbit shell");
    let folder = host.0.join("Orbit");
    serves(&folder);
    host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Serve", "API=http://localhost:9000/ sh serve.sh", "--opens"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().lines().any(|line| line.starts_with("button actions.run ") && line.ends_with(" Serve idle")));
    app.ask("command 210");
    address(&mut app, " looked for");
    // Its Terminal is read twice and more meanwhile, with the command in it.
    std::thread::sleep(std::time::Duration::from_millis(1200));
    assert_eq!(app.ask("links").trim(), "ok");
    std::fs::write(folder.join("go"), "").unwrap();
    address(&mut app, " http://localhost:4321/");
    until(|| app.ask("links").trim() == "ok http://localhost:4321/");
}

/// A server started by an action says its address once another computer is
/// in front: nothing is opened or looked for there, and the action's own
/// menu has the address.
#[test]
fn an_address_said_once_another_computer_is_in_front_is_opened_on_neither_and_kept_in_the_actions_menu() {
    let pair = Pair::new();
    terminal_in(&pair.here, "Orbit", "Orbit shell");
    terminal_in(&pair.there, "Atlas", "Atlas shell");
    let folder = pair.here.0.join("Orbit");
    serves(&folder);
    pair.here.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Serve", "sh serve.sh", "--opens"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.row("studio.Atlas").is_some());
    let button = |app: &mut App, says: &str| until(|| app.scene().lines().any(|line| line.starts_with("button actions.run ") && line.ends_with(says)));
    button(&mut app, " Serve idle");
    app.ask("command 210");
    button(&mut app, " Serve running");
    address(&mut app, " looked for");
    choose_computer(&mut app, "studio");
    see(&mut app, "active-computer studio ");
    std::fs::write(folder.join("go"), "").unwrap();
    address(&mut app, " http://localhost:4321/");
    // Time for studio to be asked about the port, which it is not.
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!app.scene().contains("port 4321"), "{}", app.scene());
    assert_eq!(app.ask("links").trim(), "ok");
    choose_computer(&mut app, THIS);
    see(&mut app, "active-computer local ");
    button(&mut app, " Serve running 4321");
    assert!(app.menu_from("button actions.run").iter().any(|item| item == "Open localhost:4321/"), "{}", app.scene());
}

/// The pages of the middle close with their computer, and a file waits in
/// its tab, with what was written in it and is not saved.
#[test]
fn a_computer_chosen_in_the_menu_comes_without_the_page_or_the_file_of_the_one_before() {
    let pair = Pair::new();
    terminal_in(&pair.here, "Orbit", "Orbit shell");
    terminal_in(&pair.there, "Atlas", "Atlas shell");
    let notes = pair.here.0.join("Orbit/notes.txt");
    std::fs::write(&notes, "Original").unwrap();
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.row("studio.Atlas").is_some());
    for (command, page) in [(400, "\ntasks "), (121, "\npulls ")] {
        app.ask(&format!("command {command}"));
        see(&mut app, page);
        choose_computer(&mut app, "studio");
        see(&mut app, "active-computer studio ");
        assert!(!app.scene().contains(page), "{page:?} stays: {}", app.scene());
        choose_computer(&mut app, THIS);
        see(&mut app, "active-computer local ");
    }
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "\nfiles-lines ");
    app.ask("select-all");
    app.ask("commit Written here");
    choose_computer(&mut app, "studio");
    see(&mut app, "active-computer studio ");
    until(|| !app.scene().contains("\nfiles-lines "));
    app.ask("commit for-the-shell");
    until(|| pair.there.ok(&["read", "1"]).contains("for-the-shell"));
    choose_computer(&mut app, THIS);
    see(&mut app, "active-computer local ");
    app.click("file-tab notes.txt");
    see(&mut app, "\nfiles-lines ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Written here"), "{}", app.scene());
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "Original");
}

/// One that connects only once it is chosen, in the menu or in Computers and
/// Phones, comes without them too: what was in front is put away as it is
/// chosen and does not come back over it.
#[test]
fn a_computer_that_connects_once_it_is_chosen_comes_without_what_was_in_front() {
    let pair = Pair::new();
    terminal_in(&pair.here, "Orbit", "Orbit shell");
    terminal_in(&pair.there, "Atlas", "Atlas shell");
    std::fs::write(pair.here.0.join("Orbit/notes.txt"), "Original").unwrap();
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.row("studio.Atlas").is_some());
    let ways = [("\ntasks ", true), ("new-workspace page ", true), ("new-workspace page ", false), ("\nfiles-lines ", true), ("\nfiles-lines ", false)];
    for (at, (what, from_menu)) in ways.into_iter().enumerate() {
        pair.run(&["bridge", "disconnect", "studio"]);
        until(|| offline(&mut app));
        match what {
            "\ntasks " => {
                app.ask("command 400");
            }
            "\nfiles-lines " => {
                app.show_files("file notes.txt");
                app.click("explorer-file notes.txt");
            }
            _ => {
                app.ask("command 81");
            }
        }
        see(&mut app, what);
        if from_menu {
            choose_computer(&mut app, "studio");
        } else {
            app.ask("computers");
            see(&mut app, "\ncomputers-row studio ");
            app.click("computers-row studio");
        }
        until(|| !app.scene().contains(what));
        see(&mut app, "active-computer studio ");
        app.ask(&format!("commit words-{at} "));
        until(|| pair.there.ok(&["read", "1"]).contains(&format!("words-{at}")));
        assert!(!app.scene().contains(what), "{what:?} is over studio: {}", app.scene());
        choose_computer(&mut app, THIS);
        see(&mut app, "active-computer local ");
    }
}

/// The processes ssh ran as, one for each try to connect.
pub fn dials(pair: &Pair) -> Vec<String> {
    std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().map(str::to_owned).collect()
}

pub fn runs(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().unwrap().success()
}

/// Has the link be as a Moonship before 0.40 left it: that wrote nothing
/// into the lock it holds.
fn begun_before(pair: &Pair) {
    let its = |path: &std::path::PathBuf| path.extension().is_some_and(|end| end == "lock") && path.file_name().unwrap().to_string_lossy().starts_with('b');
    let locks: Vec<_> = std::fs::read_dir(pair.here.0.join("r")).unwrap().map(|entry| entry.unwrap().path()).filter(its).collect();
    let [lock] = &locks[..] else { panic!("{locks:?}") };
    assert!(std::fs::read_to_string(lock).unwrap().starts_with(version!()));
    std::fs::write(lock, "").unwrap();
}

fn online(pair: &Pair) -> bool {
    pair.here.ok(&["bridge", "status", "studio"]).contains("\tonline\t")
}

/// A window that was there for long enough to begin each link that it would.
fn started(pair: &Pair) {
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| !app.way("studio").is_empty());
    std::thread::sleep(std::time::Duration::from_millis(900));
}

#[test]
fn a_link_of_the_moonship_before_an_update_is_the_new_ones_as_its_window_starts() {
    let pair = Pair::new();
    let own = dials(&pair).len();
    // One of this version stays.
    started(&pair);
    assert_eq!(dials(&pair).len(), own);
    // The one before judged less, and told the other computer so.
    std::fs::write(pair.here.0.join("gates"), "1").unwrap();
    pair.run(&["bridge", "reconnect", "studio"]);
    std::fs::remove_file(pair.here.0.join("gates")).unwrap();
    begun_before(&pair);
    let add = || pair.here.run(&["--on", "studio", "mcp", "add", "--", "serve"]);
    assert!(String::from_utf8_lossy(&add().stderr).contains("has an older Moonship: update it there"), "{:?}", add());
    // What waits here for a program over there waits on.
    let id = pair.run(&["--on", "studio", "open", "--", "sh", "-c", "read line; echo got-$line; exit 17"]);
    let mut waits = pair.here.command(&["--on", "studio", "wait", id.trim()]).spawn().unwrap();
    let before = dials(&pair);
    // Two windows that start at once begin it once.
    let mut apps = std::thread::scope(|scope| [(); 2].map(|()| scope.spawn(|| App::start(&pair.here, &["app", "--control"]))).map(|app| app.join().unwrap()));
    until(|| dials(&pair).len() > before.len() && !runs(before.last().unwrap()) && online(&pair));
    for app in &mut apps {
        until(|| app.way("studio") == "online");
    }
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(dials(&pair).len(), before.len() + 1);
    let added = add();
    assert!(added.status.success(), "{added:?}");
    assert!(waits.try_wait().unwrap().is_none());
    pair.run(&["--on", "studio", "write", id.trim(), "on\r"]);
    assert_eq!(waits.wait().unwrap().code(), Some(17));
}

/// The far end of a link lives as long as its connection, over an update of
/// its computer too, and knows then less than what runs there.
#[test]
fn a_link_begins_anew_by_itself_once_its_computer_was_updated_and_what_is_open_goes_on() {
    let (pair, update) = Pair::before_an_update("0.37");
    let id = pair.run(&["--on", "studio", "open", "--", "sh", "-c", "read line; echo got-$line; exit 17"]);
    let waits = || pair.here.command(&["--on", "studio", "wait", id.trim()]).spawn().unwrap();
    let sleep = || pair.here.run(&["--on", "studio", "sleep", "--quiet"]);
    let (mut first, before) = (waits(), dials(&pair));
    // Nothing newer is there for as long as this one is not updated.
    std::thread::sleep(std::time::Duration::from_millis(900));
    assert!(!sleep().status.success() && dials(&pair) == before);
    update();
    until(|| sleep().status.success());
    let after = dials(&pair);
    assert_eq!(after.len(), before.len() + 1);
    // What waits for its answer has it over the one it began on, and what
    // comes after goes over the next.
    let mut second = waits();
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert!(runs(before.last().unwrap()) && runs(after.last().unwrap()) && online(&pair));
    assert!(first.try_wait().unwrap().is_none() && second.try_wait().unwrap().is_none());
    pair.run(&["--on", "studio", "write", id.trim(), "on\r"]);
    assert_eq!((first.wait().unwrap().code(), second.wait().unwrap().code()), (Some(17), Some(17)));
    until(|| !runs(before.last().unwrap()));
    assert!(online(&pair) && dials(&pair) == after);
    // Lost, it comes back as any other does.
    assert!(Command::new("kill").args(["-9", after.last().unwrap()]).status().unwrap().success());
    until(|| dials(&pair).len() == after.len() + 1 && online(&pair) && sleep().status.success());
}

#[test]
fn a_link_of_the_moonship_before_goes_on_where_no_new_one_comes_about() {
    let pair = Pair::new();
    begun_before(&pair);
    let ssh = pair.here.0.join("ssh");
    let works = std::fs::read_to_string(&ssh).unwrap();
    let put = |script: &str| {
        use std::os::unix::fs::PermissionsExt;
        let new = pair.here.0.join("ssh.new");
        std::fs::write(&new, script).unwrap();
        crate::stand_ins::ready_to_run(&new);
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::rename(&new, &ssh).unwrap();
    };
    // The window's ssh is let in no more, as without the agent that has the key.
    put(&format!("#!/bin/sh\necho $$ >> '{}/connections'\necho 'dev@studio: Permission denied (publickey).' >&2\nexit 255\n", pair.here.0.display()));
    let before = dials(&pair);
    started(&pair);
    assert!(online(&pair) && runs(before.last().unwrap()) && dials(&pair).len() == before.len() + 1);
    assert_eq!(pair.run(&["--on", "studio", "open", "--", "cat"]).trim(), "1");
    // One the person disconnected stays so.
    pair.run(&["bridge", "disconnect", "studio"]);
    put(&works);
    started(&pair);
    assert!(!online(&pair) && dials(&pair).len() == before.len() + 1);
    // One that is just connecting is waited for, by whoever began it too.
    put(&works.replace("set -eu\n", "set -eu\nsleep 1\n"));
    let connects = pair.here.command(&["bridge", "connect", "studio"]).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).spawn().unwrap();
    until(|| pair.here.ok(&["bridge", "status", "studio"]).contains("\tconnecting\t"));
    begun_before(&pair);
    let _app = App::start(&pair.here, &["app", "--control"]);
    assert!(connects.wait_with_output().unwrap().status.success());
    until(|| dials(&pair).len() == before.len() + 3 && !runs(&dials(&pair)[before.len() + 1]) && online(&pair));
}

/// A name that is taken on another computer is refused there, and whoever
/// wrote it in the row reads so where they are.
#[test]
fn a_name_that_another_computer_refuses_is_said_in_front() {
    let pair = Pair::new();
    list::two_workspaces(&pair.there);
    let id = first_workspace(&pair.there.ok(&["projects", "list"])).to_owned();
    pair.there.ok(&["projects", "share", &id, "Pick the colours"]);
    let mut app = both(&pair);
    see(&mut app, "\nworkspace studio.Pick_the_colours ");
    app.menu_of("workspace studio.Pick_the_colours");
    app.choose("Rename…");
    see(&mut app, "\nrename card ");
    app.ask("commit Search");
    send_key(&mut app, 0x24, 0);
    see(&mut app, "That name is already in use here");
    // It stood there as it was asked for: the list has the old one again once
    // it was read anew.
    see(&mut app, "\nworkspace studio.Pick_the_colours ");
}

/// Each computer of the window hears that somebody is at it, by which it
/// leaves the phones alone at first.
#[test]
fn every_computer_of_a_window_hears_that_it_is_used() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.ask("focus in");
    // Each writes it down with what a phone asks of it.
    let phone = format!(r#"{{"phone":"{}","name":"iPhone","key":"{}=","relay":"http://127.0.0.1:9","address":"{}","until":4000000000,"kinds":"asks"}}"#, "4f".repeat(16), "A".repeat(43), "a".repeat(40));
    for host in [&pair.here, &pair.there] {
        until(|| {
            host.ok(&["list", "alerts", "add", &phone]);
            std::fs::read_to_string(host.0.join("state/alerts")).is_ok_and(|kept| kept.contains("\"used\":"))
        });
    }
}
