//! The Scheduled Tasks page on its main roads: a task made from its form
//! and listed with its next run. A stand-in takes GitHub's place, and the
//! clock of the tasks is off: nothing runs.
use super::*;

/// ⌘Return as a keyboard here sends it: Ctrl+Return on Linux, as the
/// buttons it stands for say there.
const COMMAND_RETURN: &str = if cfg!(target_os = "linux") { "key down 24 40000 0d 0d 0d" } else { "key down 24 100000 0d 0d 0d" };

/// Orbit, a Git project on GitHub with a Terminal in it, and the stand-in
/// `gh` with its three issues.
fn orbit(host: &Client) {
    let dir = host.0.join("Orbit");
    std::fs::create_dir_all(&dir).unwrap();
    for args in [&["init", "-b", "main"][..], &["remote", "add", "origin", "https://github.com/shop-co/shop.git"]] {
        let result = Command::new("git").args(args).current_dir(&dir).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    install_in(host, "gh", include_str!("../projects/issues-gh"));
    let out = host.command(&["open", "--", "cat"]).current_dir(dir).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TASKS_CLOCK", "off").output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn window(host: &Client) -> App {
    window_on(host, 1)
}

/// The window, with Terminal `pane` in front.
fn window_on(host: &Client, pane: u32) -> App {
    let mut app = App::launch(
        host.command(&["app", "--control"])
            .env("PATH", format!("{}:/usr/bin:/bin", host.0.display()))
            .env("MOONSHIP_TASKS_CLOCK", "off"),
    );
    app.ask("resize 1360 850");
    until(|| app.scene().contains(&format!("\npane {pane} ")));
    app.ask("focus in");
    app
}

#[test]
fn a_scheduled_task_is_made_from_its_form_and_listed_with_its_next_run() {
    let host = Client::new();
    // Claude Code is there to be the task's agent: the form's first.
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    new_form(&mut app);
    // The name has the keys first; the words are pressed into.
    app.ask("commit Nightly review");
    see(&mut app, "Nightly review\n");
    app.click("tasks field Words");
    app.ask("commit Review the commits since yesterday.");
    see(&mut app, "Review the commits since yesterday.");
    // Save stands in sight at the form's head (0.31).
    app.click("tasks button Save");
    see(&mut app, "\ntasks row Nightly review ");
    see(&mut app, "\ntasks fact When ");
    let listed = host.ok(&["tasks", "list"]);
    // A new task starts off until the person switches it on.
    for said in [r#""name":"Nightly review""#, r#""when":"weekdays 09:00""#, r#""may":"ask""#, r#""words":"Review the commits since yesterday.""#, r#""on":false"#] {
        assert!(listed.contains(said), "{said} {listed}");
    }
    assert_eq!(listed.matches(r#""id":"#).count(), 1, "{listed}");
    // A new one left for another goes aside, and New Task brings it back.
    new_form(&mut app);
    app.ask("commit Weekly notes");
    see(&mut app, "Weekly notes\n");
    app.click("tasks row Nightly review");
    see(&mut app, "What you wrote for the new task is kept: New Task brings it back.");
    app.ask("command 401");
    see(&mut app, "What you wrote before is back, as you left it.");
    assert!(app.scene().contains(" Weekly notes\n"), "{}", app.scene());
}

/// A new task is saved from where it is written with the keys its Save says:
/// from its words, in which Return alone begins a line, and from its name.
#[test]
fn a_new_task_is_saved_from_its_fields_with_the_keys_its_button_says() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    for (name, last) in [("Nightly review", "Words"), ("Weekly notes", "Name")] {
        new_form(&mut app);
        app.click("tasks field Words");
        app.ask("commit Review the commits since yesterday.");
        see(&mut app, "Review the commits since yesterday.");
        app.click("tasks field Name");
        app.ask(&format!("commit {name}"));
        see(&mut app, &format!(" {name}\n"));
        app.click(&format!("tasks field {last}"));
        app.ask(COMMAND_RETURN);
        see(&mut app, &format!("\ntasks row {name} "));
    }
    assert_eq!(host.ok(&["tasks", "list"]).matches(r#""words":"Review the commits since yesterday.""#).count(), 2);
}

/// The menu of "#" says what two keys do with an issue in it: Return links
/// it to the work, and with ⌘, on Linux with Ctrl, it is opened on GitHub.
#[test]
fn an_issue_offered_for_its_number_is_opened_with_the_keys_the_menu_says() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 81");
    see(&mut app, "\nnew-words ");
    app.ask("commit Look at #41");
    see(&mut app, " #41 Checkout button does nothing on Safari");
    app.ask(COMMAND_RETURN);
    until(|| app.ask("links").contains("https://github.com/shop-co/shop/issues/41"));
    assert!(!app.scene().contains("\nnew-linked "), "{}", app.scene());
    app.ask("key down 24 0 0d 0d 0d");
    see(&mut app, "\nnew-linked issue ");
}

#[test]
fn a_task_is_switched_from_its_head_and_deleted_by_the_question_asked_there() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    new_form(&mut app);
    app.ask("commit Nightly review");
    see(&mut app, "Nightly review\n");
    app.click("tasks field Words");
    app.ask("commit Review the commits since yesterday.");
    see(&mut app, "Review the commits since yesterday.");
    app.click("tasks button Save");
    see(&mut app, "\ntasks row Nightly review ");
    // Its switch is in its head, under its name; its row has none.
    see(&mut app, "\ntasks switch Nightly review ");
    assert!(app.scene().lines().any(|line| line.starts_with("tasks says ") && line.ends_with(" Off")), "{}", app.scene());
    // The press reaches its Core, which switches the task on; where the
    // window is a program in a Terminal to it (tests run in one on a
    // developer's computer), it refuses, and the refusal is the notice,
    // in trouble's tone.
    app.click("tasks switch Nightly review");
    until(|| {
        host.ok(&["tasks", "list"]).contains(r#""on":true"#)
            || app.scene().lines().any(|line| line.starts_with("tasks notice Bad ") && line.contains("cannot switch a task on"))
    });
    // Delete… asks in the head, in place of its buttons.
    app.click("tasks button More");
    app.choose("Delete…");
    see(&mut app, "Its history goes; the workspaces its runs made stay.");
    assert!(!app.scene().contains("\ntasks button Run Now "), "{}", app.scene());
    app.click("tasks button Delete");
    until(|| !host.ok(&["tasks", "list"]).contains(r#""id":"#));
}

#[test]
fn each_named_row_under_the_list_opens_its_page_lit_and_esc_closes_it() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    for (button, command, page) in [("button pull-requests", 121, "\npulls page "), ("button tasks", 400, "\ntasks page ")] {
        // A row stands from the first use of its page on.
        app.ask(&format!("command {command}"));
        see(&mut app, page);
        app.ask("key down 35 0 1b 1b 1b"); // Esc
        until(|| !app.scene().contains(page));
        app.click(button);
        see(&mut app, page);
        // The row of the page open is lit (0.30).
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("{button} ")) && line.contains(" lit")));
        app.ask("key down 35 0 1b 1b 1b"); // Esc
        until(|| !app.scene().contains(page));
    }
}

/// The conversation of Claude Code the chat in Orbit goes on with.
const KEPT: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";

#[test]
fn repeat_this_on_a_message_opens_a_new_task_with_its_words_its_profile_and_its_conversation() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    crate::made_up::claude_conversation(&host.0, folder, KEPT, "Review the commits since yesterday.", "Nightly review", crate::made_up::now());
    // A chat of that conversation, with what was said in it.
    let script = format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\",\"session\":\"{KEPT}\"}}\n{}\n{}\n",
        r#"{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}"#,
        r#"{"after":0,"set":[{"id":"i1","kind":"user","text":"Review the commits since yesterday.","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-8000,"ms":7000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"Two commits since yesterday, both fine."}]}"#
    );
    std::fs::write(host.0.join("chat.jsonl"), script).unwrap();
    let out = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", host.0.join("chat.jsonl").to_str().unwrap()]).current_dir(folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    // The chat in front, and Claude Code's restart asked about before.
    host.ok(&["focus", "2"]);
    std::fs::create_dir_all(host.0.join("state")).unwrap();
    std::fs::write(host.0.join("state/claude-hook"), "no\n").unwrap();
    let mut app = window_on(&host, 2);
    // Its menu has what its row has, then Repeat This…, once the window
    // knows which agents a task's messages go to.
    let mut menu = Vec::new();
    until(|| {
        menu = app.menu_of("talk-said i1");
        menu.iter().any(|said| said == "Repeat This…")
    });
    let at = |item: &str| menu.iter().position(|said| said == item);
    assert!(at("Copy") == Some(0) && at("Reply") < at("Repeat This…") && at("Repeat This…").is_some(), "{menu:?}");
    // A right press on the words: the menu is at the pointer, of no button.
    assert!(!app.scene().contains("\nmenu-from "), "{}", app.scene());
    app.choose("Repeat This…");
    see(&mut app, "\ntasks field Words ");
    assert!(app.scene().lines().any(|line| line.starts_with("tasks field Words ") && line.ends_with(" Review the commits since yesterday.")), "{}", app.scene());
    see(&mut app, " One Conversation, a New Message Each Run\n");
    see(&mut app, " Nightly review · Claude Code\n");
    // Its profile is the form's too, where each run is a new workspace.
    app.click("tasks select Where");
    app.choose("A New Workspace Each Run");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks select Agent ") && line.ends_with(" Claude Code")));
    // What each choice of what it may do lets it do stands under its name.
    app.menu_from("tasks select May");
    let scene = app.scene();
    let rows: Vec<&str> = scene.lines().filter(|line| line.starts_with("menu-row ")).collect();
    assert!(rows.len() == 5 && rows[0].ends_with(" Plan First") && rows.iter().filter(|row| row.contains(" ticked ")).count() == 1, "{scene}");
    assert_eq!(scene.lines().filter(|line| line.starts_with("menu-line ")).count(), 5, "{scene}");
}

/// A new task runs with the account new work opens on, as its form says,
/// and is kept with it.
#[test]
fn a_new_tasks_form_opens_on_the_default_account() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "[claude@work]\nname = Work\n").unwrap();
    std::fs::write(host.0.join("config/settings"), "new-work-agent = claude@work\n").unwrap();
    orbit(&host);
    let mut app = window(&host);
    new_form(&mut app);
    until(|| app.scene().lines().any(|line| line.starts_with("tasks select Agent ") && line.ends_with(" Claude Code · Work")));
    app.ask("commit Nightly review");
    app.click("tasks field Words");
    app.ask("commit Review the commits since yesterday.");
    see(&mut app, "Review the commits since yesterday.");
    app.click("tasks button Save");
    until(|| host.ok(&["tasks", "list"]).contains(r#""name":"Nightly review""#));
    assert!(host.ok(&["tasks", "list"]).contains(r#""profile":"claude@work""#), "{}", host.ok(&["tasks", "list"]));
}

/// A task made by a person on the command line, in Orbit: its id.
fn task(host: &Client, name: &str, when: &str) -> String {
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    let told = host.ok(&["tasks", "add", name, "--when", when, "--words", "Look at what changed.", "--project", folder.to_str().unwrap()]);
    let id = told.split_once(r#""id":""#).and_then(|(_, rest)| rest.split_once('"')).map(|(id, _)| id.to_owned());
    id.unwrap_or_else(|| panic!("{told}"))
}

/// Opens the form of a new task, once it knows the project it works in.
fn new_form(app: &mut App) {
    app.ask("command 401");
    see(app, "\ntasks field Name ");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks select Project ") && line.ends_with(" Orbit")));
}

/// Opens Scheduled Tasks on the task named.
fn tasks_on(app: &mut App, name: &str) {
    app.click("button tasks");
    see(app, &format!("\ntasks row {name} "));
    app.click(&format!("tasks row {name}"));
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("tasks row {name} ")) && line.contains(" chosen ")));
}

#[test]
fn esc_on_the_delete_question_takes_its_buttons_with_it_and_return_then_opens_the_task() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    task(&host, "Backup", "daily 09:00");
    let mut app = window(&host);
    tasks_on(&mut app, "Backup");
    app.click("tasks button More");
    app.choose("Delete…");
    see(&mut app, "Delete “Backup”?");
    // The keys go to the question's Delete: after the switch and Cancel.
    for _ in 0..3 {
        send_key(&mut app, 0x30, 0);
    }
    // Esc puts the question away; Return then opens the task, as it does
    // where nothing has the keys, and deletes nothing.
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("Delete “Backup”?"));
    app.ask("key down 24 0 0d 0d 0d");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(host.ok(&["tasks", "list"]).contains(r#""name":"Backup""#), "it was deleted: {}", app.scene());
    see(&mut app, "\ntasks title Edit Task ");
}

#[test]
fn the_delete_question_goes_with_its_task_and_never_moves_to_another() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let backup = task(&host, "Backup", "daily 09:00");
    task(&host, "Nightly review", "daily 22:00");
    let mut app = window(&host);
    tasks_on(&mut app, "Backup");
    app.click("tasks button More");
    app.choose("Delete…");
    see(&mut app, "Delete “Backup”?");
    // Deleted elsewhere meanwhile: once the list says so, another task is
    // chosen, and nothing asks to delete it.
    host.ok(&["tasks", "remove", &backup]);
    until(|| !app.scene().contains("\ntasks row Backup "));
    see(&mut app, "\ntasks title Nightly review ");
    let scene = app.scene();
    assert!(!scene.contains(" Delete “") && !scene.contains("\ntasks button Delete "), "{scene}");
    assert!(host.ok(&["tasks", "list"]).contains(r#""name":"Nightly review""#));
}

/// The "…" of a task is that task's as long as its menu stands open: once
/// the task is deleted elsewhere, what was chosen in it is done to no other.
#[test]
fn what_a_tasks_menu_offers_is_never_done_to_the_task_that_took_its_place() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let backup = task(&host, "Backup", "daily 09:00");
    task(&host, "Nightly review", "daily 22:00");
    let mut app = window(&host);
    tasks_on(&mut app, "Backup");
    app.click("tasks button More");
    host.ok(&["tasks", "remove", &backup]);
    until(|| !app.scene().contains("\ntasks row Backup "));
    see(&mut app, "\ntasks title Nightly review ");
    app.choose("Duplicate");
    see(&mut app, "That task is gone: nothing was done.");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(host.ok(&["tasks", "list"]).matches(r#""name":"Nightly review"#).count(), 1);
    // Its own menu does what it says to it.
    app.click("tasks button More");
    app.choose("Duplicate");
    until(|| host.ok(&["tasks", "list"]).matches(r#""name":"Nightly review"#).count() == 2);
}

/// The one row a task has in the Sidebar, by its id, as the scene tells it.
fn task_row(app: &mut App, id: &str) -> Option<String> {
    app.scene().lines().find(|line| line.starts_with(&format!("task {id} "))).map(str::to_owned)
}

/// Its row says these words.
#[track_caller]
fn row_says(app: &mut App, id: &str, words: &str) {
    let deadline = patience();
    while !task_row(app, id).is_some_and(|row| row.contains(words)) {
        assert!(std::time::Instant::now() < deadline, "no {words:?} in the row of {id}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A task has its row in the Sidebar whether the window has a bar at its
/// foot or not, and a press on that of one that never ran shows that task
/// on its page, not the first there.
#[test]
fn a_task_has_its_row_with_no_bar_at_the_foot_and_the_row_opens_that_task() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "bar = off\n").unwrap();
    task(&host, "Backup", "daily 09:00");
    let review = task(&host, "Nightly review", "daily 22:00");
    let mut app = window(&host);
    row_says(&mut app, &review, " Nightly review | No runs yet | Not run yet");
    assert!(!app.scene().contains("\nfoot bar "), "{}", app.scene());
    app.click(&format!("task {review}"));
    see(&mut app, "\ntasks title Nightly review ");
    assert!(app.scene().lines().any(|line| line.starts_with("tasks row Nightly review ") && line.contains(" chosen ")), "{}", app.scene());
}

/// The rows of another computer's tasks stand as it comes in front again,
/// until it has told them anew. They went for that while, and the rows under
/// them moved up and down again under the pointer.
#[test]
fn the_rows_of_a_computers_tasks_stay_as_it_comes_in_front_again() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Orbit", "Orbit shell");
    }
    let review = task(&pair.there, "Nightly review", "daily 22:00");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some() && app.row("local.Orbit").is_some());
    app.click("workspace studio.Orbit");
    row_says(&mut app, &review, " Nightly review | ");
    for _ in 0..3 {
        app.click("workspace local.Orbit");
        see(&mut app, "active-computer local ");
        // Long enough for this computer to be asked for its own.
        std::thread::sleep(std::time::Duration::from_millis(1500));
        app.click("workspace studio.Orbit");
        see(&mut app, "active-computer studio ");
        let back = std::time::Instant::now();
        while back.elapsed() < std::time::Duration::from_millis(500) {
            assert!(task_row(&mut app, &review).is_some(), "{:?} after it was gone to: {}", back.elapsed(), app.scene());
        }
    }
}

/// A run of task `id` that ended an hour ago, as its computer keeps it: it
/// went on in the conversation `KEPT`, in Terminal `terminal`.
fn ran(host: &Client, id: &str, terminal: u32) {
    ran_in(host, id, &["w-gone"], terminal);
}

/// Runs of task `id` in the conversation `KEPT`, an hour apart, each in the
/// workspace its Terminal was in then.
fn ran_in(host: &Client, id: &str, workspaces: &[&str], terminal: u32) {
    let first = crate::made_up::now() / 1000 - 3600 * workspaces.len() as u64;
    let runs = workspaces.iter().zip(1u64..).map(|(workspace, n)| {
        let began = first + (n - 1) * 3600;
        let ended = began + 60;
        format!(
            r#"{{"run":"r{n}","slot":{began},"how":"clock","began":{began},"ended":{ended},"end":"done","workspace":"{workspace}","terminal":{terminal},"chat":"9589f30a032635c2f587d6c0f2866404","agent":"claude","session":"{KEPT}"}}"#
        ) + "\n"
    });
    let tasks = host.0.join("state/tasks");
    assert!(tasks.is_dir(), "{}", tasks.display());
    let folder = tasks.join(id);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("history"), runs.collect::<String>()).unwrap();
}

/// The last run of a task is its conversation. Its Terminal ended with it,
/// and once the computer was started anew another one has its number: here
/// the shell in Orbit, which neither the task's row nor Open on its page
/// takes for it.
#[test]
fn a_tasks_last_run_opens_its_conversation_and_no_terminal_that_has_its_number_since() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    crate::made_up::claude_conversation(&host.0, folder.to_str().unwrap(), KEPT, "Review the commits since yesterday.", "Nightly review", crate::made_up::now());
    let atlas = terminal_in(&host, "Atlas", "Atlas shell");
    host.ok(&["focus", &atlas]);
    // Claude Code's restart was asked about before.
    std::fs::create_dir_all(host.0.join("state")).unwrap();
    std::fs::write(host.0.join("state/claude-hook"), "no\n").unwrap();
    let review = task(&host, "Nightly review", "daily 22:00");
    ran(&host, &review, 1);
    let mut app = window_on(&host, 2);
    row_says(&mut app, &review, " Nightly review | 1 run | ");
    app.click(&format!("task {review}"));
    see(&mut app, "\npane 3 ");
    // The run's own Open goes there too, and starts nothing twice.
    app.click("workspace local.Atlas");
    see(&mut app, "\npane 2 ");
    app.click("button tasks");
    see(&mut app, "\ntasks run 0 ");
    app.click("tasks button Open");
    see(&mut app, "\npane 3 ");
    assert!(!app.scene().contains("\ntasks page "), "{}", app.scene());
    let layout = host.ok(&["layout"]);
    assert_eq!(layout.lines().filter(|line| line.starts_with("tab ")).count(), 3, "{layout}");
}

/// A task that goes on in one conversation has its row beside those of the
/// workspaces the conversation was in: they are the person's, with all that
/// is at work there, and stay in the list as it runs.
#[test]
fn a_task_in_a_conversation_leaves_the_persons_own_rows_in_the_list() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    agent_in(&host, "Orbit", &[("working", "Reading", "Reviewing the commits")]);
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    crate::made_up::claude_conversation(&host.0, folder.to_str().unwrap(), KEPT, "Review the commits since yesterday.", "Nightly review", crate::made_up::now());
    let id = |name: &str| {
        let list = host.ok(&["projects", "list"]);
        let at = list.split(r#"{"id":""#).find(|one| one.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("{list}"));
        at.split('"').next().unwrap().to_owned()
    };
    host.ok(&["projects", "share", &id("main"), "Second look"]);
    let told = host.ok(&["tasks", "add", "Nightly review", "--when", "daily 22:00", "--words", "Review them again.", "--conversation", "claude", KEPT]);
    let review = told.split_once(r#""id":""#).and_then(|(_, rest)| rest.split_once('"')).unwrap_or_else(|| panic!("{told}")).0.to_owned();
    let mut app = window(&host);
    until(|| agent_row(&mut app, "local.2").is_some() && app.row("local.Second_look").is_some());
    ran_in(&host, &review, &[&id("main"), &id("Second look")], 3);
    app.ask("focus out");
    app.ask("focus in");
    row_says(&mut app, &review, " Nightly review | 2 runs | ");
    assert!(agent_row(&mut app, "local.2").is_some() && app.row("local.Second_look").is_some(), "{}", app.scene());
}

/// A task of a conversation in a worktree of the project has its row there
/// before it ever ran, as every other task.
#[test]
fn a_task_in_a_conversation_of_a_worktree_has_its_row_before_it_ran() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let committed = Command::new("git").args(["-c", "user.name=Ada", "-c", "user.email=ada@orbit.dev", "commit", "-q", "--allow-empty", "-m", "Begin"]).current_dir(host.0.join("Orbit")).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").status().unwrap();
    assert!(committed.success());
    let list = host.ok(&["projects", "list"]);
    let own = list.split(r#"{"id":""#).nth(1).and_then(|rest| rest.split('"').next()).unwrap();
    host.ok(&["projects", "create", own, "Fix login"]);
    let list = host.ok(&["projects", "list"]);
    let folder = list.split_once(r#""name":"Fix login","folder":""#).and_then(|(_, rest)| rest.split_once('"')).unwrap_or_else(|| panic!("{list}")).0;
    crate::made_up::claude_conversation(&host.0, folder, KEPT, "Why does the login fail?", "Login", crate::made_up::now());
    let told = host.ok(&["tasks", "add", "Look again", "--when", "daily 22:00", "--words", "Does it still fail?", "--conversation", "claude", KEPT]);
    assert!(told.contains(&format!(r#""folder":"{folder}""#)), "{told}");
    let look = told.split_once(r#""id":""#).and_then(|(_, rest)| rest.split_once('"')).unwrap().0;
    let mut app = window(&host);
    row_says(&mut app, look, " Look again | No runs yet | Not run yet");
    assert!(app.row("local.Fix_login").is_some(), "{}", app.scene());
}

/// A task that went on in a conversation and then starts a new workspace
/// each time leaves the one of the conversation in the list: no run of it
/// made that one.
#[test]
fn a_task_changed_to_start_new_workspaces_leaves_that_of_its_conversation_in_the_list() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let committed = Command::new("git").args(["-c", "user.name=Ada", "-c", "user.email=ada@orbit.dev", "commit", "-q", "--allow-empty", "-m", "Begin"]).current_dir(host.0.join("Orbit")).env("HOME", &host.0).status().unwrap();
    assert!(committed.success());
    let id = |name: &str| {
        let list = host.ok(&["projects", "list"]);
        let at = list.split(r#"{"id":""#).find(|one| one.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("{list}"));
        at.split('"').next().unwrap().to_owned()
    };
    for name in ["Fix login", "Nightly"] {
        host.ok(&["projects", "create", &id("main"), name]);
    }
    let review = task(&host, "Nightly review", "daily 22:00");
    // The first run went on in a conversation, with the mode it had; the
    // second made its own workspace.
    ran_in(&host, &review, &[&id("Fix login"), &id("Nightly")], 0);
    let history = host.0.join("state/tasks").join(&review).join("history");
    let mut runs: Vec<String> = std::fs::read_to_string(&history).unwrap().lines().map(str::to_owned).collect();
    runs[0] = runs[0].replacen('{', r#"{"met":"auto · opus","#, 1);
    std::fs::write(&history, runs.join("\n") + "\n").unwrap();
    let mut app = window(&host);
    row_says(&mut app, &review, " Nightly review | 2 runs | ");
    until(|| app.row("local.Nightly").is_none());
    assert!(app.row("local.Fix_login").is_some(), "{}", app.scene());
}

/// A right press on a task's row in the Sidebar offers its last run, the
/// task on its page, and all that page can do with it; what is done there
/// the row says at once.
#[test]
fn a_right_press_on_a_tasks_row_in_the_sidebar_offers_its_last_run_and_all_its_page_does() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    task(&host, "Backup", "daily 09:00");
    let review = task(&host, "Nightly review", "daily 22:00");
    let mut app = window(&host);
    row_says(&mut app, &review, " Not run yet");
    let row = format!("task {review}");
    let own = ["Turn Off", "Run Now", "Edit…", "Duplicate", "Delete…"];
    let menu = app.menu_of(&row);
    assert_eq!(menu, [&["Show in Scheduled Tasks"][..], &own].concat());
    app.choose("Turn Off");
    see(&mut app, "\ntasks title Nightly review ");
    see(&mut app, "\ntasks switch Nightly review ");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks switch Nightly review ") && line.ends_with(" off")));
    // The switch turns as it is pressed, before its computer has done it.
    until(|| host.ok(&["tasks", "list"]).matches(r#""on":false"#).count() == 1);
    row_says(&mut app, &review, " | Off");
    // Off the page again, and once it has run.
    ran(&host, &review, 1);
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\ntasks page "));
    app.ask("focus out");
    app.ask("focus in");
    row_says(&mut app, &review, " | 1 run | ");
    let menu = app.menu_of(&row);
    assert_eq!(menu, ["Open Last Run", "Show in Scheduled Tasks", "Turn On", "Run Now", "Edit…", "Duplicate", "Delete…"]);
    // Turned on elsewhere while the menu stood open, it stays on.
    host.ok(&["tasks", "resume", &review]);
    app.choose("Turn On");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks switch Nightly review ") && line.ends_with(" on")));
    until(|| !host.ok(&["tasks", "list"]).contains(r#""on":false"#));
    app.menu_of(&row);
    app.choose("Edit…");
    see(&mut app, "\ntasks title Edit Task ");
    assert!(app.scene().lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(" Nightly review")), "{}", app.scene());
    // Another choice while the page stands open is that task's too.
    let backup = app.scene().lines().find(|line| line.starts_with("task ") && line.contains(" Backup | ")).map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" ")).unwrap();
    app.menu_of(&backup);
    app.choose("Delete…");
    see(&mut app, "Delete “Backup”?");
    assert!(host.ok(&["tasks", "list"]).contains(r#""name":"Backup""#));
}

/// The task the arrow keys go to is always in sight in a list longer than
/// the page, and as tasks are deleted elsewhere the ones left stand where
/// one looks, not over it.
#[test]
fn the_tasks_shown_stay_in_sight_as_the_keys_go_down_and_as_the_list_gets_short() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let made: Vec<String> = (10..40).map(|n| task(&host, &format!("Job{n}"), "daily 09:00")).collect();
    let mut app = window(&host);
    app.click("button tasks");
    let chosen = |app: &mut App| app.scene().lines().find(|line| line.starts_with("tasks row Job") && line.contains(" chosen ")).and_then(|line| line.split(' ').nth(2).map(str::to_owned));
    until(|| chosen(&mut app).is_some());
    let first = chosen(&mut app).unwrap();
    let mut went = vec![first];
    for _ in 1..made.len() {
        send_key(&mut app, 0x7d, 0);
        until(|| chosen(&mut app).is_some_and(|now| now != *went.last().unwrap()));
        went.push(chosen(&mut app).unwrap());
    }
    went.pop();
    while let Some(before) = went.pop() {
        send_key(&mut app, 0x7e, 0);
        until(|| chosen(&mut app).as_ref() == Some(&before));
    }
    // The wheel turns it, whatever the keys were on.
    let row = app.scene().lines().find(|line| line.starts_with("tasks row Job")).unwrap().to_owned();
    let r: Vec<i32> = row.split(' ').skip(3).take(2).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("wheel {} {} -5000", r[0] + 20, r[1] + 20));
    until(|| chosen(&mut app).is_none() && app.scene().contains("\ntasks row Job"));
    for id in &made[2..] {
        host.ok(&["tasks", "remove", id]);
    }
    until(|| app.scene().contains("\ntasks row Job10 ") && app.scene().contains("\ntasks row Job11 "));
}

/// A right press on a task's row opens it, and offers where the pointer is
/// all that can be done with that one.
#[test]
fn a_right_press_on_a_tasks_row_offers_all_that_can_be_done_with_it() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    task(&host, "Backup", "daily 09:00");
    task(&host, "Nightly review", "daily 22:00");
    let mut app = window(&host);
    tasks_on(&mut app, "Backup");
    let menu = app.menu_of("tasks row Nightly review");
    assert_eq!(menu, ["Turn Off", "Run Now", "Edit…", "Duplicate", "Delete…"]);
    see(&mut app, "\ntasks title Nightly review ");
    app.choose("Turn Off");
    let off = |host: &Client| host.ok(&["tasks", "list"]).split(r#""id":"#).filter(|task| task.contains(r#""on":false"#)).map(|task| task.contains(r#""name":"Nightly review""#)).collect::<Vec<_>>();
    until(|| !off(&host).is_empty());
    assert_eq!(off(&host), [true]);
    // Asked of the row, Delete… still asks, in the head of that task.
    app.menu_of("tasks row Backup");
    app.choose("Delete…");
    see(&mut app, "Delete “Backup”?");
}

#[test]
fn a_change_made_while_a_save_is_on_its_way_is_saved_after_it() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    task(&host, "Backup", "weekly mon 09:00");
    let mut app = window(&host);
    tasks_on(&mut app, "Backup");
    app.click("tasks button Edit");
    see(&mut app, "\ntasks day Wed ");
    // Two days in one turn: the second while the first's save is on its
    // way. Both are saved.
    app.at_once(&["click-on tasks day Wed".to_owned(), "click-on tasks day Fri".to_owned()]);
    until(|| host.ok(&["tasks", "list"]).contains(r#""when":"weekly mon,wed,fri 09:00""#));
}

/// What was changed last in a task's form that closed while the save before
/// it was on its way is saved too: closed by Done, and with the whole page.
#[test]
fn a_change_made_just_before_the_form_closes_is_saved_too() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    task(&host, "Backup", "weekly mon 09:00");
    let mut app = window(&host);
    for (closes, days) in [("click-on tasks button Done", "mon,wed,fri"), ("command 7", "mon")] {
        tasks_on(&mut app, "Backup");
        app.click("tasks button Edit");
        see(&mut app, "\ntasks day Wed ");
        app.at_once(&["click-on tasks day Wed".to_owned(), "click-on tasks day Fri".to_owned(), closes.to_owned()]);
        until(|| host.ok(&["tasks", "list"]).contains(&format!(r#""when":"weekly {days} 09:00""#)));
        app.ask("command 7");
    }
}

/// A new task left for another while it is being made is made once: New Task
/// does not bring it back. Refused, it does, with why.
#[test]
fn a_new_task_set_aside_while_it_is_being_made_is_not_brought_back_once_made() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    task(&host, "Backup", "weekly mon 09:00");
    let mut app = window(&host);
    tasks_on(&mut app, "Backup");
    let write = |app: &mut App, name: &str| {
        new_form(app);
        app.ask(&format!("commit {name}"));
        app.click("tasks field Words");
        app.ask("commit Sum up the week.");
        see(app, "Sum up the week.");
        app.at_once(&["click-on tasks button Save".to_owned(), "click-on tasks row Backup".to_owned()]);
    };
    let named = |scene: &str, name: &str| scene.lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(name));
    write(&mut app, "Weekly notes");
    until(|| app.scene().contains("\ntasks row Weekly notes "));
    new_form(&mut app);
    let scene = app.scene();
    assert!(!named(&scene, " Weekly notes") && !scene.contains("What you wrote before is back"), "{scene}");
    assert_eq!(host.ok(&["tasks", "list"]).matches(r#""name":"Weekly notes""#).count(), 1);
}

/// New tasks half written and left are all kept: New Task brings back the
/// one left last, and the one before it once that one is let go. A template
/// only looked at is none of them.
#[test]
fn new_tasks_left_half_written_all_come_back_and_a_template_only_looked_at_takes_no_ones_place() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    let named = |app: &mut App, name: &str| until(|| app.scene().lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(name)));
    let close = |app: &mut App| {
        app.ask("command 7");
        until(|| !app.scene().contains("\ntasks page "));
    };
    let template = |app: &mut App, name: &str| {
        app.ask("command 400");
        see(app, &format!("\ntasks template {name} "));
        app.click(&format!("tasks template {name}"));
        until(|| app.scene().lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(name)));
    };
    new_form(&mut app);
    app.ask("commit Weekly notes");
    named(&mut app, " Weekly notes");
    close(&mut app);
    template(&mut app, "Dependency report");
    close(&mut app);
    template(&mut app, "Nightly review");
    app.ask("commit  of Orbit");
    named(&mut app, " Nightly review of Orbit");
    close(&mut app);
    for name in [" Nightly review of Orbit", " Weekly notes"] {
        new_form(&mut app);
        named(&mut app, name);
        see(&mut app, "What you wrote before is back");
        app.click("tasks button Cancel");
    }
    new_form(&mut app);
    let scene = app.scene();
    assert!(!scene.contains("What you wrote before is back") && !scene.contains(" Weekly notes") && !scene.contains(" of Orbit"), "{scene}");
}

/// A new task being written is this window's alone until it is saved: a
/// quit asks first, with its form open and with the page gone.
#[test]
fn a_quit_asks_before_a_new_task_half_written_is_lost() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    new_form(&mut app);
    app.ask("commit Weekly notes");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(" Weekly notes")));
    for page in [true, false] {
        if !page {
            app.ask("command 7");
            until(|| !app.scene().contains("\ntasks page "));
        }
        app.ask("command 23");
        see(&mut app, "A new scheduled task you did not save is lost.");
        app.click("quit stay");
        until(|| !app.scene().contains("\nquit "));
    }
    // Back in its form and saved, there is nothing to ask about.
    new_form(&mut app);
    see(&mut app, "What you wrote before is back");
    app.click("tasks field Words");
    app.ask("commit Sum up the week.");
    see(&mut app, "Sum up the week.");
    app.click("tasks button Save");
    until(|| app.scene().contains("\ntasks row Weekly notes "));
    until(|| !app.scene().contains("\ntasks field Name "));
    // Quit is answered by the window's end.
    let _ = std::io::Write::write_all(app.child.stdin.as_mut().unwrap(), b"command 23\n");
    until(|| app.child.try_wait().unwrap().is_some());
}

#[test]
fn a_saves_answer_leaves_a_new_tasks_form_opened_since_as_it_is() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    new_form(&mut app);
    app.ask("commit Weekly notes");
    app.click("tasks field Words");
    app.ask("commit Sum up the week.");
    see(&mut app, "Sum up the week.");
    // Saved and left at once, and another begun: the first's answer
    // leaves the other's form as it is, and its task is listed.
    app.at_once(&["click-on tasks button Save".to_owned(), "click-on tasks button Cancel".to_owned(), "command 401".to_owned(), "commit Second thoughts".to_owned()]);
    until(|| host.ok(&["tasks", "list"]).contains(r#""name":"Weekly notes""#));
    until(|| app.scene().contains("\ntasks row Weekly notes "));
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(" Second thoughts")), "{scene}");
}

/// Refused once its form was left by Cancel, a new task is said to be not
/// made, and New Task has it back with why: not before, while it may still
/// be made.
#[test]
fn a_new_task_refused_after_cancel_is_said_and_comes_back() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    new_form(&mut app);
    app.ask("commit Weekly notes");
    app.click("tasks field Words");
    app.ask("commit Sum up the week.");
    app.click("tasks field At");
    app.ask("select-all");
    app.ask("commit 25:00");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks field At ") && line.ends_with(" 25:00")));
    // Its computer answers only once another form is open.
    let core = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-STOP", &core]).status().unwrap().success());
    let held = PausedBridge(Some(core));
    app.at_once(&["click-on tasks button Save".to_owned(), "click-on tasks button Cancel".to_owned(), "command 401".to_owned()]);
    until(|| app.scene().lines().any(|line| line.starts_with("tasks field Name ") && !line.ends_with(" Weekly notes")));
    assert!(!app.scene().contains("What you wrote before is back"), "{}", app.scene());
    drop(held);
    see(&mut app, "The new task was not made. ");
    app.ask("command 401");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(" Weekly notes")));
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("tasks notice Bad ") && line.contains("25:00")), "{scene}");
}

#[test]
fn a_saves_answer_never_stamps_another_tasks_form() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    task(&host, "Backup", "weekly mon 09:00");
    task(&host, "Nightly review", "weekly mon 22:00");
    let mut app = window(&host);
    tasks_on(&mut app, "Backup");
    app.click("tasks button Edit");
    see(&mut app, "\ntasks day Wed ");
    // A change, Done and another task's form, at once: the change's answer
    // comes to that form, and is not its own.
    let lines = ["click-on tasks day Wed", "click-on tasks button Done", "click-on tasks row Nightly review", "click-on tasks button Edit"];
    app.at_once(&lines.map(str::to_owned));
    until(|| host.ok(&["tasks", "list"]).contains(r#""when":"weekly mon,wed 09:00""#));
    until(|| app.scene().lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(" Nightly review")));
    std::thread::sleep(std::time::Duration::from_millis(500));
    // Its own change is saved, over the task as its form read it.
    app.click("tasks day Fri");
    until(|| host.ok(&["tasks", "list"]).contains(r#""when":"weekly mon,fri 22:00""#));
}

/// Pull Requests and Scheduled Tasks answer the keys alike: what is typed
/// is a search at once, the arrows go through the list with the caret in it,
/// and Esc empties it before it leaves the page.
#[test]
fn what_is_typed_on_a_list_page_is_a_search_at_once_and_esc_empties_it_before_it_leaves() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    for name in ["Backup", "Bench", "Sweep"] {
        task(&host, name, "daily 09:00");
    }
    let mut app = window(&host);
    for (command, page, field, row) in [(121, "pulls", "pulls field Filter ", None), (400, "tasks", "tasks search ", Some("tasks row "))] {
        let open = format!("\n{page} page ");
        app.ask(&format!("command {command}"));
        see(&mut app, &open);
        see(&mut app, &format!("\n{field}"));
        let holds = |app: &mut App, words: &str| app.scene().lines().any(|line| line.starts_with(field) && line.ends_with(words));
        let chosen = |app: &mut App| app.scene().lines().find(|line| row.is_some_and(|row| line.starts_with(row)) && line.contains(" chosen ")).map(str::to_owned);
        until(|| row.is_none() || chosen(&mut app).is_some());
        type_keys(&mut app, "e");
        until(|| holds(&mut app, " e"));
        if row.is_some() {
            let was = chosen(&mut app);
            send_key(&mut app, 0x7d, 0);
            until(|| chosen(&mut app).is_some_and(|now| was.as_ref() != Some(&now)));
            assert!(holds(&mut app, " e"), "{}", app.scene());
        }
        app.ask("key down 35 0 1b 1b 1b");
        until(|| !holds(&mut app, " e"));
        assert!(app.scene().contains(&open), "{}", app.scene());
        app.ask("key down 35 0 1b 1b 1b");
        until(|| !app.scene().contains(&open));
    }
}

/// What is written in each field of Scheduled Tasks is selected and copied
/// there, by their keys, by the Edit menu and by the pointer, also where it
/// leaves the page before it is let go.
#[test]
fn every_field_of_scheduled_tasks_is_written_in_and_copied_from() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    task(&host, "Backup", "daily 09:00");
    let mut app = window(&host);
    let write = |app: &mut App, field: &str, words: &str| {
        app.click(field);
        app.ask("select-all");
        type_keys(app, words);
        type_made(app, &host);
        let (start, end) = (format!("{field} "), format!(" {words}é"));
        until(|| app.scene().lines().any(|line| line.starts_with(&start) && line.ends_with(&end)));
        app.ask("select-all");
        assert_eq!(app.ask("copy"), format!("ok {words}é\n"));
        assert_eq!(app.dragged_over(field), [format!("{words}é"), format!("{words}é")], "{field}");
    };
    app.ask("command 400");
    see(&mut app, "\ntasks row Backup ");
    write(&mut app, "tasks search", "Search");
    new_form(&mut app);
    write(&mut app, "tasks field Name", "Name");
    write(&mut app, "tasks field Words", "Words");
}
