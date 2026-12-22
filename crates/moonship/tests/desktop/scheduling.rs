//! The Scheduled Tasks and Issues pages on their main roads: a task made
//! from its form and listed with its next run, and an issue read and a
//! workspace started from it with its words and picture. A stand-in takes
//! GitHub's place, a folder the one its pictures come from, and the clock
//! of the tasks is off: nothing runs.
use super::*;

/// ⌘Return as a keyboard here sends it: Ctrl+Return on Linux, as the
/// buttons it stands for say there.
const COMMAND_RETURN: &str = if cfg!(target_os = "linux") { "key down 24 40000 0d 0d 0d" } else { "key down 24 100000 0d 0d 0d" };

/// Orbit, a Git project on GitHub with a Terminal in it, the stand-in `gh`
/// with its three issues, and the picture one of them shows.
fn orbit(host: &Client) {
    let dir = host.0.join("Orbit");
    std::fs::create_dir_all(&dir).unwrap();
    for args in [&["init", "-b", "main"][..], &["remote", "add", "origin", "https://github.com/shop-co/shop.git"]] {
        let result = Command::new("git").args(args).current_dir(&dir).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    install_in(host, "gh", include_str!("../projects/issues-gh"));
    std::fs::create_dir_all(host.0.join("pictures")).unwrap();
    std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/desktop/photo.jpg"), host.0.join("pictures/checkout.jpg")).unwrap();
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
            .env("MOONSHIP_TASKS_CLOCK", "off")
            .env("MOONSHIP_ISSUE_PICTURES", host.0.join("pictures")),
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
fn an_issue_is_read_and_a_workspace_started_from_it_with_its_words_and_picture() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    see(&mut app, "\nissues picture 0 ");
    app.click("issues button Start a Workspace");
    see(&mut app, "\nnew-file 0 ");
    let scene = app.scene();
    let words = scene.lines().find_map(|line| line.strip_prefix("new-words field ")).unwrap_or_else(|| panic!("{scene}"));
    // The issue is the chip over the field (0.31); its words are the field's.
    assert!(words.contains(" text On Safari 18 the **Pay** button") && !words.contains("Closes #41"), "{words}");
    assert!(scene.lines().any(|line| line.starts_with("new-linked issue ") && line.ends_with(" #41 Checkout button does nothing on Safari")), "{scene}");
    assert!(scene.contains(" checkout.jpg | "), "{scene}");
}

#[test]
fn an_issues_words_keep_what_was_written_on_the_page_before_them_for_after() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Half a thought");
    // The issue's words take the page, and it says the others are kept:
    // one with no picture, which would want an agent to go to.
    app.ask("command 402");
    see(&mut app, "\nissues row #38 ");
    app.click("issues row #38");
    see(&mut app, "#38 · Orbit · opened");
    app.click("issues button Start a Workspace");
    see(&mut app, "Your earlier draft is kept");
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("new-linked issue ") && line.contains(" #38 ")), "{scene}");
    // Left, the page has what was written before it again.
    app.click("workspace local.Orbit");
    until(|| !app.scene().contains("new-workspace page "));
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    let scene = app.scene();
    let words = scene.lines().find_map(|line| line.strip_prefix("new-words field ")).unwrap_or_else(|| panic!("{scene}"));
    assert!(words.ends_with(" text Half a thought"), "{words}");
}

#[test]
fn each_named_row_under_the_list_opens_its_page_lit_and_esc_closes_it() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    for (button, page) in [("button issues", "\nissues page "), ("button tasks", "\ntasks page ")] {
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

/// A right press on an issue's row offers what can be done with it before
/// it is read too: what needs its words is done once they are here, and
/// never to another issue.
#[test]
fn a_right_press_on_an_issues_row_offers_what_can_be_done_also_before_it_is_read() {
    let host = Client::new();
    orbit(&host);
    let gh = include_str!("../projects/issues-gh");
    let read = "  printf('{\"data\":{\"viewer\":{\"login\":\"mira\",\"id\":\"U_mira\"},\"repository\":{\"id\":\"R_shop\",\"issue\":%s,";
    let slow = gh.replace(read, &format!("  while ($n != 41 && -f \"$ENV{{HOME}}/held\") {{ select(undef, undef, undef, 0.05); }}\n{read}"));
    assert_eq!(slow.matches("/held").count(), 1);
    install_in(&host, "gh", &slow);
    std::fs::write(host.0.join("held"), "").unwrap();
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    let menu = app.menu_of("issues row #38");
    assert_eq!(menu, ["Start a Workspace", "Ask the Agent to Look Into It", "Edit…", "Close as Done", "Close as Not Planned", "Open on GitHub"]);
    app.choose("Edit…");
    // Another one chosen meanwhile is not the one to be edited.
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    app.menu_of("issues row #35");
    app.choose("Edit…");
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!app.scene().contains("\nissues title Edit Issue "), "{}", app.scene());
    std::fs::remove_file(host.0.join("held")).unwrap();
    see(&mut app, "\nissues title Edit Issue ");
    see(&mut app, "Images load slowly on the product list");
    app.click("issues button Cancel");
    // Closed from its row, without its words.
    app.menu_of("issues row #38");
    app.choose("Close as Done");
    until(|| host.0.join("gh-state/closed-38").exists());
    assert!(!host.0.join("gh-state/closed-35").exists() && !host.0.join("gh-state/closed-41").exists());
}

/// What cannot be done from the page is said over it. Esc puts the words
/// away and leaves the page, and so does a press on them.
#[test]
fn what_the_issues_page_cannot_do_is_said_over_it() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("animate off");
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    // The one Terminal there is goes: no agent can be asked any more.
    host.ok(&["close", "1"]);
    until(|| !app.scene().contains("\npane 1 "));
    let ask = |app: &mut App| -> [i32; 4] {
        app.menu_of("issues row #41");
        app.choose("Ask the Agent to Look Into It");
        see(app, " Open a workspace with an agent first: its agent is asked.");
        rect_of(&app.scene(), "opening failed ")
    };
    let away = |app: &mut App| {
        until(|| !app.scene().contains("\nopening failed "));
        assert!(app.scene().contains("\nissues row #41 "), "{}", app.scene());
    };
    let drawn = |app: &mut App, [x, y, width, height]: [i32; 4]| -> Vec<u8> {
        let frame = host.0.join("said.png");
        app.ask(&format!("frame {}", frame.display()));
        let (across, _, rgba) = ::desktop::png::read(&frame).unwrap();
        (y..y + height).flat_map(|y| rgba[(y as usize * across + x as usize) * 4..][..width as usize * 4].to_vec()).collect()
    };
    let place = ask(&mut app);
    let with = drawn(&mut app, place);
    send_key(&mut app, 0x35, 0);
    away(&mut app);
    assert!(with != drawn(&mut app, place), "the words are under the page");
    ask(&mut app);
    app.click("opening failed");
    away(&mut app);
}

/// A new issue on its way is read as soon as it is made, also under a menu:
/// what the menu offers is done to the issue it was opened for.
#[test]
fn what_an_issues_menu_offers_is_done_to_it_though_a_new_one_was_made_and_read_meanwhile() {
    let host = Client::new();
    orbit(&host);
    held(&host);
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    app.ask("commit Crash on launch");
    app.click("issues button Make Issue");
    until(|| made_and_drafted(&host).0 == "1");
    app.menu_of("issues row #38");
    std::fs::remove_file(host.0.join("held")).unwrap();
    see(&mut app, "#101 · Orbit · opened");
    app.choose("Close as Done");
    let closed = |n: u64| host.0.join(format!("gh-state/closed-{n}")).exists();
    until(|| closed(38) || closed(101));
    assert!(closed(38) && !closed(101));
    // Its labels are too: one it has goes from it.
    see(&mut app, "#38 · Orbit · opened");
    std::fs::write(host.0.join("held"), "").unwrap();
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    app.ask("commit Checkout is blank");
    app.click("issues button Make Issue");
    until(|| made_and_drafted(&host).0 == "2");
    app.click("issues row #35");
    see(&mut app, "\nissues pick Labels ");
    app.click("issues pick Labels");
    until(|| app.menu().contains(&"performance".to_owned()));
    std::fs::remove_file(host.0.join("held")).unwrap();
    see(&mut app, "#102 · Orbit · opened");
    app.choose("performance");
    let labels = |of: &str| std::fs::read_to_string(host.0.join("gh-state").join(of)).unwrap_or_default();
    until(|| !(labels("unlabels-35") + &labels("labels-35") + &labels("labels-102")).is_empty());
    assert_eq!([labels("unlabels-35"), labels("labels-35"), labels("labels-102")], ["performance\n", "", ""]);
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

/// The rectangle of the last line that starts so: of the item read where
/// the page's head has the same.
fn last_rect(scene: &str, start: &str) -> [i32; 4] {
    let line = scene.lines().rfind(|line| line.starts_with(start)).unwrap_or_else(|| panic!("no {start}in {scene}"));
    let n: Vec<i32> = line[start.len()..].split(' ').take(4).map(|n| n.parse().unwrap_or_else(|_| panic!("{line}"))).collect();
    [n[0], n[1], n[2], n[3]]
}

#[test]
fn an_issues_edit_is_saved_to_it_alone_and_goes_once_another_is_made_and_read() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    // Edit, from the issue's "…".
    let [x, y, w, h] = last_rect(&app.scene(), "issues button More ");
    app.ask(&format!("click {} {}", x + w / 2, y + h / 2));
    app.choose("Edit…");
    see(&mut app, "\nissues title Edit Issue ");
    // A new issue over it, made: the page reads it, and #41's edit is not
    // over it to be saved there.
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    app.ask("commit Crash on launch");
    app.click("issues button Make Issue");
    see(&mut app, "Issue #101 was made.");
    see(&mut app, "#101 · Orbit · opened");
    let scene = app.scene();
    assert!(!scene.contains("\nissues title Edit Issue ") && !scene.contains("\nissues button Save "), "{scene}");
    assert!(!host.0.join("gh-state/title-101").exists());
}

/// Atlas, a second Git project on GitHub, with a Terminal in it.
fn atlas(host: &Client) {
    let dir = host.0.join("Atlas");
    std::fs::create_dir_all(&dir).unwrap();
    for args in [&["init", "-b", "main"][..], &["remote", "add", "origin", "https://github.com/shop-co/atlas.git"]] {
        let result = Command::new("git").args(args).current_dir(&dir).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    terminal_in(host, "Atlas", "Notes");
}

/// A click on the middle of the row of issue `n` of `project`.
fn row_of(app: &mut App, n: u64, project: &str) -> String {
    let (start, end) = (format!("issues row #{n} "), format!(" · {project}"));
    // Each project's are read by themselves: those of one may be there first.
    let mut line = String::new();
    until(|| {
        line = app.scene().lines().find(|line| line.starts_with(&start) && line.ends_with(&end)).map(str::to_owned).unwrap_or_default();
        !line.is_empty()
    });
    let r: Vec<i32> = line[start.len()..].split(' ').take(4).map(|n| n.parse().unwrap_or_else(|_| panic!("{line}"))).collect();
    format!("click {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2)
}

#[test]
fn an_issue_made_while_a_row_of_another_project_was_chosen_is_read_in_its_own() {
    let host = Client::new();
    orbit(&host);
    atlas(&host);
    let mut app = window(&host);
    app.ask("command 402");
    until(|| app.scene().lines().any(|line| line.starts_with("issues row #38 ") && line.ends_with(" · Atlas")));
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    let scene = app.scene();
    let made_in = scene.lines().find_map(|line| line.strip_prefix("issues pick NewProject ")).and_then(|rest| rest.splitn(5, ' ').nth(4)).unwrap_or_else(|| panic!("{scene}")).to_owned();
    let other = if made_in == "Orbit" { "Atlas" } else { "Orbit" };
    app.ask("commit Crash on launch");
    // Made, and a row of the other project chosen before it is answered:
    // the issue made is read where it was made.
    let row = row_of(&mut app, 38, other);
    app.at_once(&["click-on issues button Make Issue".to_owned(), row]);
    see(&mut app, "Issue #101 was made.");
    see(&mut app, &format!("#101 · {made_in} · opened"));
}

/// No project on GitHub yet: Make Issue says so, and what was written is
/// made there once there is one, also with the page left meanwhile.
#[test]
fn a_new_issue_with_no_project_yet_says_what_is_missing_and_keeps_its_words() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Notes");
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues button New Issue ");
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    app.ask("commit Crash on launch");
    app.click("issues button Make Issue");
    see(&mut app, "Open a folder of a project on GitHub first: the issue is made there.");
    app.ask("command 121");
    until(|| !app.scene().contains("\nissues "));
    orbit(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues button New Issue");
    until(|| app.scene().lines().any(|line| line.starts_with("issues field Title ") && line.ends_with(" Crash on launch")));
    assert!(app.scene().lines().any(|line| line.starts_with("issues pick NewProject ") && line.ends_with(" Orbit")), "{}", app.scene());
    app.click("issues button Make Issue");
    see(&mut app, "Issue #101 was made.");
    assert_eq!(std::fs::read_to_string(host.0.join("gh-state/new-1")).unwrap(), "Crash on launch");
}

#[test]
fn a_comment_being_written_stays_in_front_as_a_new_issue_is_made() {
    let host = Client::new();
    orbit(&host);
    held(&host);
    let mut app = window(&host);
    app.ask("resize 1360 1300");
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    app.ask("commit Crash on launch");
    app.click("issues button Make Issue");
    until(|| made_and_drafted(&host).0 == "1");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    app.click("issues field Comment");
    app.ask("commit Seen on an iPad");
    std::fs::remove_file(host.0.join("held")).unwrap();
    see(&mut app, "Issue #101 was made.");
    see(&mut app, "\nissues row #101 ");
    app.ask("commit  too.");
    let scene = app.scene();
    assert!(scene.contains("#41 · Orbit · opened") && scene.lines().any(|line| line.starts_with("issues field Comment ") && line.ends_with(" Seen on an iPad too.")), "{scene}");
}

/// An edit left half done, and the issue's words written anew by others
/// meanwhile: it comes back with its own title and their words, and Save
/// leaves those as they are.
#[test]
fn an_edit_left_half_done_undoes_nothing_that_others_wrote_meanwhile() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("resize 1360 1300");
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    let edit = |app: &mut App| {
        let [x, y, w, h] = last_rect(&app.scene(), "issues button More ");
        app.ask(&format!("click {} {}", x + w / 2, y + h / 2));
        app.choose("Edit…");
        see(app, "\nissues title Edit Issue ");
    };
    let says = |app: &mut App, field: &str, words: &str| app.scene().lines().any(|line| line.starts_with(&format!("issues field {field} ")) && line.ends_with(words));
    edit(&mut app);
    app.ask("commit  18");
    until(|| says(&mut app, "EditTitle", " nothing on Safari 18"));
    app.click("issues row #38");
    see(&mut app, "#38 · Orbit · opened");
    std::fs::write(host.0.join("gh-state/body-of-41"), "Safari alone does it.").unwrap();
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    edit(&mut app);
    assert!(says(&mut app, "EditTitle", " nothing on Safari 18") && says(&mut app, "EditBody", " Safari alone does it."), "{}", app.scene());
    app.click("issues button Save");
    see(&mut app, " Saved.");
    assert_eq!(std::fs::read_to_string(host.0.join("gh-state/body-of-41")).unwrap(), "Safari alone does it.");
    assert!(std::fs::read_to_string(host.0.join("gh-state/title-41")).unwrap().ends_with(" nothing on Safari 18"));
}

#[test]
fn a_comment_answered_once_another_issue_is_read_leaves_the_words_written_for_it() {
    let host = Client::new();
    orbit(&host);
    // GitHub takes a comment at once and answers late while `slow` is there.
    let gh = include_str!("../projects/issues-gh");
    let slow = gh.replace(r#"add("comments-$id", "$body\n"); print"#, r#"add("comments-$id", "$body\n"); sleep 3 if -f "$ENV{HOME}/slow"; print"#);
    assert_ne!(slow, gh);
    install_in(&host, "gh", &slow);
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    app.click("issues field Comment");
    app.ask("commit Seen on an iPad too.");
    see(&mut app, " Seen on an iPad too.\n");
    std::fs::write(host.0.join("slow"), "").unwrap();
    // ⌘Return sends it from its field, as Comment.
    app.ask(COMMAND_RETURN);
    until(|| host.0.join("gh-state/comments-41").exists());
    // Another issue read while it is answered, and words written for it:
    // the answer leaves them.
    app.click("issues row #38");
    see(&mut app, "#38 · Orbit · opened");
    app.click("issues field Comment");
    app.ask("commit Words for this one.");
    see(&mut app, "Commented.");
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("issues field Comment ") && line.ends_with(" Words for this one.")), "{scene}");
}

/// A comment on its way as the page goes is so on the page opened after: its
/// issue says so, and it is not sent again; another issue takes one of its
/// own meanwhile.
/// GitHub takes a comment on #41 and a new issue at once, and answers once
/// the file `held` is gone.
fn held(host: &Client) {
    let gh = include_str!("../projects/issues-gh");
    let wait = r#"{ select(undef, undef, undef, 0.05); }"#;
    let slow = gh
        .replace(r#"add("comments-$id", "$body\n"); print"#, &format!(r#"add("comments-$id", "$body\n"); while ($id == 41 && -f "$ENV{{HOME}}/held") {wait} print"#))
        .replace(r#"printf('{"data":{"createIssue""#, &format!(r#"while (-f "$ENV{{HOME}}/held") {wait} printf('{{"data":{{"createIssue""#));
    assert_eq!(slow.matches("/held").count(), 2);
    install_in(host, "gh", &slow);
    std::fs::write(host.0.join("held"), "").unwrap();
}

/// Opens the Issues page with an issue an agent drafted in its form.
fn with_a_drafted_issue(host: &Client) -> App {
    let orbit = host.0.join("Orbit");
    let out = host.command(&["issues", "new", "Crash on launch", "--body", "On every Mac.", "--project", orbit.to_str().unwrap()]).env("MOONSHIP_TERMINAL", "1").output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("drafted"), "{out:?}");
    let mut app = window(host);
    app.ask("command 402");
    see(&mut app, "\nissues draft ");
    app.click("issues draft");
    see(&mut app, "\nissues button Discard Draft ");
    app
}

/// How many issues GitHub made, and how many wait as drafts.
fn made_and_drafted(host: &Client) -> (String, usize) {
    (std::fs::read_to_string(host.0.join("gh-state/made")).unwrap_or_default(), std::fs::read_dir(host.0.join("state/issue-drafts")).map_or(0, Iterator::count))
}

#[test]
fn a_draft_whose_issue_is_being_made_is_not_discarded() {
    let host = Client::new();
    orbit(&host);
    held(&host);
    let mut app = with_a_drafted_issue(&host);
    app.click("issues button Make Issue");
    until(|| made_and_drafted(&host).0 == "1");
    see(&mut app, "\nissues button Making… ");
    app.click("issues button Discard Draft");
    assert!(app.scene().contains("\nissues button Making… "), "{}", app.scene());
    assert_eq!(made_and_drafted(&host).1, 1);
    std::fs::remove_file(host.0.join("held")).unwrap();
    see(&mut app, "Issue #101 was made.");
    until(|| made_and_drafted(&host) == ("1".into(), 0));
}

/// The page left before GitHub answered: the draft is gone all the same once
/// its issue is made, and no second one can be made of it.
#[test]
fn a_draft_goes_with_the_issue_made_of_it_also_with_the_page_left() {
    let host = Client::new();
    orbit(&host);
    held(&host);
    let mut app = with_a_drafted_issue(&host);
    app.click("issues button Make Issue");
    until(|| made_and_drafted(&host).0 == "1");
    app.ask("command 121");
    until(|| !app.scene().contains("\nissues "));
    std::fs::remove_file(host.0.join("held")).unwrap();
    until(|| made_and_drafted(&host) == ("1".into(), 0));
    app.ask("command 402");
    see(&mut app, "\nissues row #101 ");
    assert!(!app.scene().contains("\nissues draft "), "{}", app.scene());
}

#[test]
fn a_comment_on_its_way_as_the_page_went_is_never_sent_twice() {
    let host = Client::new();
    orbit(&host);
    held(&host);
    let mut app = window(&host);
    app.ask("resize 1360 1300");
    let comments = |number: u32| std::fs::read_to_string(host.0.join(format!("gh-state/comments-{number}"))).unwrap_or_default();
    let field = |app: &mut App, words: &str| app.scene().lines().any(|line| line.starts_with("issues field Comment ") && line.ends_with(words));
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    app.click("issues field Comment");
    app.ask("commit Seen on an iPad too.");
    // ⌘Return sends it from its field, as Comment.
    app.ask(COMMAND_RETURN);
    until(|| !comments(41).is_empty());
    // Pull Requests over the page, and Issues again.
    app.ask("command 121");
    until(|| !app.scene().contains("\nissues "));
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    see(&mut app, " Commenting…");
    assert!(field(&mut app, " Seen on an iPad too."), "{}", app.scene());
    app.click("issues field Comment");
    app.ask(COMMAND_RETURN);
    app.click("issues button Comment");
    // Another issue has nothing on its way.
    app.click("issues row #38");
    see(&mut app, "#38 · Orbit · opened");
    assert!(!app.scene().contains(" Commenting…"), "{}", app.scene());
    app.click("issues field Comment");
    app.ask("commit Words for this one.");
    app.ask(COMMAND_RETURN);
    see(&mut app, " Commented.");
    assert_eq!(comments(38), "Words for this one.\n");
    // Answered while it is read, it is in the issue and no longer written.
    app.click("issues row #41");
    see(&mut app, " Commenting…");
    std::fs::remove_file(host.0.join("held")).unwrap();
    until(|| field(&mut app, " ") && !app.scene().contains(" Commenting…"));
    assert_eq!(comments(41), "Seen on an iPad too.\n");
}

#[test]
fn what_was_written_for_an_issue_is_there_again_once_another_page_was_opened_over_it() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    app.click("issues field Comment");
    app.ask("commit Seen on an iPad too.");
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    app.ask("commit Crash on launch");
    // Pull Requests over it, and Issues again.
    app.ask("command 121");
    until(|| !app.scene().contains("\nissues "));
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues button New Issue");
    see(&mut app, "What you wrote before is back, as you left it.");
    assert!(app.scene().lines().any(|line| line.starts_with("issues field Title ") && line.ends_with(" Crash on launch")), "{}", app.scene());
    app.click("issues button Cancel");
    app.click("issues row #41");
    until(|| app.scene().lines().any(|line| line.starts_with("issues field Comment ") && line.ends_with(" Seen on an iPad too.")));
    // Cancelled, the form is empty.
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    assert!(!app.scene().contains("Crash on launch"), "{}", app.scene());
}

/// What is written on the Issues page is this window's alone until it is
/// sent: a quit asks first, with the page open and with it gone.
#[test]
fn a_quit_asks_before_what_is_written_on_the_issues_page_is_lost() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("resize 1360 1300");
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    app.click("issues field Comment");
    app.ask("commit Seen on an iPad too.");
    for page in [true, false] {
        if !page {
            app.ask("command 121");
            until(|| !app.scene().contains("\nissues "));
        }
        app.ask("command 23");
        see(&mut app, "What you wrote on the Issues page and did not send is lost.");
        app.click("quit stay");
        until(|| !app.scene().contains("\nquit "));
    }
    // Sent, there is nothing to ask about.
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    until(|| app.scene().lines().any(|line| line.starts_with("issues field Comment ") && line.ends_with(" Seen on an iPad too.")));
    app.click("issues button Comment");
    see(&mut app, " Commented.");
    // Quit is answered by the window's end.
    let _ = std::io::Write::write_all(app.child.stdin.as_mut().unwrap(), b"command 23\n");
    until(|| app.child.try_wait().unwrap().is_some());
}

/// `n` more issues are on GitHub, over those of the stand-in.
fn many_issues(host: &Client, n: u64) {
    let kept = host.0.join("gh-state");
    std::fs::create_dir_all(&kept).unwrap();
    for i in 1..=n {
        std::fs::write(kept.join(format!("new-{i}")), format!("Report {i}")).unwrap();
    }
    std::fs::write(kept.join("made"), n.to_string()).unwrap();
}

#[test]
fn the_issues_shown_stay_in_sight_as_the_keys_go_down_and_as_the_list_gets_short() {
    let host = Client::new();
    orbit(&host);
    many_issues(&host, 40);
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "issues listing ready 43 of 43");
    let chosen = |app: &mut App| app.scene().lines().find(|line| line.starts_with("issues row #") && line.contains(" chosen ")).and_then(|line| line.split(' ').nth(2).map(str::to_owned));
    until(|| chosen(&mut app).is_some());
    // Down with the keys and up again: the row they are on is always in sight.
    let mut went = vec![chosen(&mut app).unwrap()];
    for _ in 0..30 {
        send_key(&mut app, 0x7d, 0);
        until(|| chosen(&mut app).is_some_and(|now| now != *went.last().unwrap()));
        went.push(chosen(&mut app).unwrap());
    }
    while went.pop().is_some() && !went.is_empty() {
        send_key(&mut app, 0x7e, 0);
        until(|| chosen(&mut app).as_ref() == went.last());
    }
    // Somebody closes all but a few: they stand where one looks, not over it.
    let list = app.scene().lines().find(|line| line.starts_with("issues row #") && line.contains(" chosen ")).unwrap().to_owned();
    let r: Vec<i32> = list.split(' ').skip(3).take(2).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("wheel {} {} -5000", r[0] + 20, r[1] + 20));
    see(&mut app, "\nissues row #35 ");
    for n in 101..=140 {
        std::fs::write(host.0.join(format!("gh-state/closed-{n}")), "COMPLETED").unwrap();
    }
    app.menu_of("issues row #35");
    app.choose("Close as Done");
    see(&mut app, "issues listing ready 2 of 2");
    let scene = app.scene();
    assert!(scene.contains("\nissues row #41 ") && scene.contains("\nissues row #38 "), "{scene}");
}

/// The issues Show More put to the list stay as it is read anew, which it is
/// after everything done to one and now and then by itself; a page that
/// could not be read is said, and can be asked for again.
#[test]
fn issues_loaded_by_show_more_stay_as_the_list_is_read_anew() {
    let host = Client::new();
    orbit(&host);
    many_issues(&host, 40);
    let kept = host.0.join("gh-state");
    std::fs::write(kept.join("page"), "10").unwrap();
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "issues listing ready 10 of 43 more\n");
    see(&mut app, "\nissues title ");
    let more = |app: &mut App| {
        let row = app.scene().lines().find(|line| line.starts_with("issues row #")).unwrap().to_owned();
        let r: Vec<i32> = row.split(' ').skip(3).take(2).map(|n| n.parse().unwrap()).collect();
        app.ask(&format!("wheel {} {} -5000", r[0] + 20, r[1] + 20));
        app.still();
        let [x, y, w, h] = last_rect(&app.scene(), "issues more ");
        app.ask(&format!("click {} {}", x + w - 20, y + h / 2));
    };
    more(&mut app);
    see(&mut app, "issues listing ready 20 of 43 more\n");
    more(&mut app);
    see(&mut app, "issues listing ready 30 of 43 more\n");
    // One is closed: the list is read anew, as far as it was shown.
    app.menu_of("issues row #115");
    app.choose("Close as Done");
    see(&mut app, "issues listing ready 30 of 42 more\n");
    assert!(!app.scene().contains("\nissues row #115 "), "{}", app.scene());
    std::fs::write(kept.join("no-more"), "").unwrap();
    more(&mut app);
    see(&mut app, "try again later");
    see(&mut app, " 30 of 42 shown · Show More\n");
    std::fs::remove_file(kept.join("no-more")).unwrap();
    more(&mut app);
    see(&mut app, "issues listing ready 40 of 42 more\n");
    // Another question begins with one page.
    app.ask("commit Report");
    send_key(&mut app, 0x24, 0);
    see(&mut app, "issues listing ready 10 of 42 more\n");
}

/// Pull Requests, Issues and Scheduled Tasks answer the keys alike: what is
/// typed is a search at once, the arrows go through the list with the caret
/// in it, and Esc empties it before it leaves the page.
#[test]
fn what_is_typed_on_a_list_page_is_a_search_at_once_and_esc_empties_it_before_it_leaves() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    for name in ["Backup", "Bench", "Sweep"] {
        task(&host, name, "daily 09:00");
    }
    let mut app = window(&host);
    for (command, page, field, row) in [(121, "pulls", "pulls field Filter ", None), (402, "issues", "issues field Search ", Some("issues row #")), (400, "tasks", "tasks search ", Some("tasks row "))] {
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

/// Esc on a new issue with something in it says first that another leaves it
/// unmade. Written on at the keyboard, it says so again before its words go.
#[test]
fn a_new_issue_written_on_after_esc_says_again_that_the_next_one_leaves_it() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    let said = "Press Esc again to leave this issue unmade";
    for words in ["Crash", " on launch"] {
        app.click("issues field Title");
        type_keys(&mut app, words);
        until(|| !app.scene().contains(said));
        // Its field first, then the issue.
        send_key(&mut app, 0x35, 0);
        send_key(&mut app, 0x35, 0);
        until(|| app.scene().contains(said));
    }
    assert!(app.scene().lines().any(|line| line.starts_with("issues field Title ") && line.ends_with(" Crash on launch")), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nissues button Make Issue "));
}

/// What is written in each field of Issues and of Scheduled Tasks is
/// selected and copied there, by their keys, by the Edit menu and by the
/// pointer, also where it leaves the page before it is let go.
#[test]
fn every_field_of_issues_and_scheduled_tasks_is_written_in_and_copied_from() {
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
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    write(&mut app, "issues field Search", "Search");
    send_key(&mut app, 0x35, 0);
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    write(&mut app, "issues field Comment", "Comment");
    let [x, y, w, h] = last_rect(&app.scene(), "issues button More ");
    app.ask(&format!("click {} {}", x + w / 2, y + h / 2));
    app.choose("Edit…");
    see(&mut app, "\nissues title Edit Issue ");
    write(&mut app, "issues field EditTitle", "Its title");
    write(&mut app, "issues field EditBody", "Its words");
    app.click("issues button New Issue");
    see(&mut app, "\nissues button Make Issue ");
    write(&mut app, "issues field Title", "New title");
    write(&mut app, "issues field Body", "New words");
    app.ask("command 400");
    see(&mut app, "\ntasks row Backup ");
    write(&mut app, "tasks search", "Search");
    new_form(&mut app);
    write(&mut app, "tasks field Name", "Name");
    write(&mut app, "tasks field Words", "Words");
}

/// A workspace that waits for its issue's pictures is let go with another
/// issue read, also where that one has the same number in its project.
#[test]
fn a_start_that_waits_for_its_pictures_never_starts_the_issue_of_that_number_in_another_project() {
    let host = Client::new();
    orbit(&host);
    atlas(&host);
    // The picture is there once somebody writes it.
    let picture = host.0.join("pictures/checkout.jpg");
    std::fs::remove_file(&picture).unwrap();
    assert!(Command::new("mkfifo").arg(&picture).status().unwrap().success());
    let mut app = window(&host);
    app.ask("command 402");
    until(|| app.scene().lines().any(|line| line.starts_with("issues row #41 ") && line.ends_with(" · Atlas")));
    let row = row_of(&mut app, 41, "Orbit");
    app.ask(&row);
    see(&mut app, "#41 · Orbit · opened");
    let row = row_of(&mut app, 41, "Atlas");
    app.at_once(&["click-on issues button Start a Workspace".to_owned(), row]);
    // Read before the window is asked for anything else.
    std::thread::sleep(std::time::Duration::from_millis(700));
    see(&mut app, "#41 · Atlas · opened");
    std::fs::write(&picture, "").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let scene = app.scene();
    assert!(!scene.contains("\nnew-workspace page ") && scene.contains("#41 · Atlas · opened"), "{scene}");
    assert!(scene.contains("\nissues button Start a Workspace "), "{scene}");
}

#[test]
fn an_issue_of_another_project_with_the_same_number_is_never_shown_as_the_one_read() {
    let host = Client::new();
    orbit(&host);
    atlas(&host);
    // Atlas's #41 is its own, and is read slowly while `slow` is there.
    let gh = include_str!("../projects/issues-gh");
    let two = gh
        .replace("  41 => ['Checkout button does nothing on Safari',", r#"  41 => [($in =~ /"name":"atlas"/ ? 'Atlas starts slowly' : 'Checkout button does nothing on Safari'),"#)
        .replace(r#"} elsif ($in =~ /issue\(number:\$n\)/) {"#, "} elsif ($in =~ /issue\\(number:\\$n\\)/) {\n  sleep 3 if -f \"$ENV{HOME}/slow\" && $in =~ /\"name\":\"atlas\"/;");
    assert_eq!(two.matches("Atlas starts slowly").count() + two.matches("sleep 3").count(), 2, "{two}");
    install_in(&host, "gh", &two);
    let mut app = window(&host);
    app.ask("command 402");
    until(|| app.scene().lines().any(|line| line.starts_with("issues row #41 ") && line.ends_with(" · Atlas")));
    let row = row_of(&mut app, 41, "Orbit");
    app.ask(&row);
    see(&mut app, "#41 · Orbit · opened");
    see(&mut app, "\nissues title Checkout button");
    // Atlas's #41 chosen: while it is read, Orbit's is not shown for it.
    std::fs::write(host.0.join("slow"), "").unwrap();
    let row = row_of(&mut app, 41, "Atlas");
    app.ask(&row);
    until(|| app.scene().lines().any(|line| line.starts_with("issues row #41 ") && line.contains(" chosen ") && line.ends_with(" · Atlas")));
    let scene = app.scene();
    assert!(!scene.contains("\nissues title Checkout button"), "{scene}");
    see(&mut app, "\nissues title Atlas starts slowly");
}
