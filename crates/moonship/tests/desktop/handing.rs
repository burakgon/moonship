//! Notes of a review and lines of a file on their way to the agent that
//! works in the same workspace.
use super::*;

/// Says who it is and what it does, takes a paste in brackets as the real
/// agents do, and keeps every byte it is given.
pub(super) const AGENT: &str = r#"#!/bin/sh
stty raw -echo
printf '\033]2;%s\007\033]7501;state=%s:app=codex\007\033[?2004h' "${1:-Codex}" "${2:-idle}"
exec cat > "$HOME/given-$MOONSHIP_TERMINAL"
"#;

/// A Codex in its own program that tells no status of its own, as one
/// typed in a shell: its title, bracketed paste, and what it is given.
const QUIET_AGENT: &str = r#"#!/bin/sh
stty raw -echo
printf '\033]2;%s\007\033[?2004h' "${1:-Codex}"
exec cat > "$HOME/given-$MOONSHIP_TERMINAL"
"#;

/// A project with a file nobody has committed, its shell in front.
pub(super) fn project(host: &Client) {
    install_in(host, ".local/bin/codex", AGENT);
    github_fixture(host);
    std::fs::write(host.0.join("Orbit/notes.txt"), "First\nSecond\nThird\n").unwrap();
}

/// An agent in the project's folder, once it has said what it does.
pub(super) fn agent(host: &Client, name: &str, state: &str) -> String {
    agent_in(host, &host.0.join("Orbit"), name, state)
}

/// The same in another folder.
pub(super) fn agent_in(host: &Client, folder: &std::path::Path, name: &str, state: &str) -> String {
    let program = host.0.join(".local/bin/codex");
    let out = host.command(&["open", "--tab", "--", program.to_str().unwrap(), name, state]).current_dir(folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    until(|| host.ok(&["status"]).lines().any(|line| line.starts_with(&format!("{id}\t"))));
    id
}

/// What an agent was given, every byte of it.
fn given(host: &Client, id: &str) -> String {
    std::fs::read_to_string(host.0.join(format!("given-{id}"))).unwrap_or_default()
}

/// Writes a note on "First", the first line of the only new file. Git says
/// two things about the file before it.
#[track_caller]
pub(super) fn note(app: &mut App, text: &str) {
    app.ask("review-changes");
    see(app, "change-line 2 ");
    app.click("change-line 2");
    app.click("change comment");
    app.ask(&format!("commit {text}"));
    app.click("change save");
    see(app, "change-note 0 ");
}

/// A note an agent was given stays on its lines, sent, until it is
/// resolved (0.31): the review still shows it.
#[track_caller]
fn kept_its_notes(app: &mut App) {
    app.ask("review-changes");
    see(app, "change-line 2 ");
    see(app, "change-note 0 ");
}

/// The agent has these words in its prompt: in the brackets of one paste,
/// and without the Return that would send them.
#[track_caller]
pub(super) fn takes(app: &mut App, host: &Client, id: &str, wanted: &[&str]) {
    let deadline = patience();
    while !given(host, id).ends_with("\x1b[201~") {
        assert!(std::time::Instant::now() < deadline, "{id} has {:?}\n{}", given(host, id), app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let given = given(host, id);
    assert!(given.starts_with("\x1b[200~") && given.matches("\x1b[200~").count() == 1, "{given:?}");
    for words in wanted {
        assert!(given.contains(words), "no {words:?} in {given:?}");
    }
}

/// A window on the project, with its first Terminal in front.
pub(super) fn window(host: &Client, state: &str) -> App {
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.state == state) && app.scene().contains("pane 1 "));
    app
}

/// Nothing covers the Terminal in front: no file, no review, no card.
#[track_caller]
fn uncovered(app: &mut App, id: &str) {
    see(app, &format!("\npane {id} "));
    let scene = app.scene();
    for cover in ["\nchanges ", "files-lines ", "\nbehind ", " card "] {
        assert!(!scene.contains(cover), "{cover}covers the agent: {scene}");
    }
}

#[test]
fn notes_of_a_review_go_to_the_one_agent_of_the_workspace_and_wait_there_for_return() {
    let host = Client::new();
    project(&host);
    let codex = agent(&host, "Codex", "working");
    let mut app = window(&host, "working");
    note(&mut app, "Why this line?");
    app.click("notes-head send");
    takes(&mut app, &host, &codex, &["notes.txt", "First", "Why this line?"]);
    uncovered(&mut app, &codex);
    app.ask("commit  Thanks.");
    until(|| given(&host, &codex).ends_with("Thanks."));
    assert!(host.ok(&["read", "1"]).trim().is_empty());
    kept_its_notes(&mut app);
}

#[test]
fn of_several_agents_in_a_workspace_the_one_chosen_gets_the_words_and_the_others_nothing() {
    let host = Client::new();
    project(&host);
    let layout = agent(&host, "Fix the layout", "working");
    let tests = agent(&host, "Write the tests", "idle");
    let mut app = window(&host, "working");
    // The one looked at last is offered first.
    app.click(&format!("tab {tests}"));
    see(&mut app, &format!("\npane {tests} "));
    app.click(&format!("tab {layout}"));
    see(&mut app, &format!("\npane {layout} "));
    note(&mut app, "Cover this one too");
    // Send names the one looked at last; its chevron offers each of them.
    see(&mut app, " Send 1 Note to Codex\n");
    assert_eq!(app.menu_from("notes-head more"), ["Codex · this Terminal", "Codex · Write the tests", "New Terminal with Codex", "Copy Notes as Text"]);
    // With nobody chosen, nothing is sent and the notes stay.
    assert!(app.scene().contains("change-note 0 "), "{}", app.scene());
    app.click("notes-head more");
    app.choose("Codex · Write the tests");
    takes(&mut app, &host, &tests, &["notes.txt", "Cover this one too"]);
    uncovered(&mut app, &tests);
    assert_eq!(given(&host, &layout), "");
}

#[test]
fn notes_that_were_not_sent_are_there_for_the_next_window_and_stay_once_sent() {
    let host = Client::new();
    project(&host);
    let codex = agent(&host, "Codex", "idle");
    let mut app = window(&host, "quiet");
    note(&mut app, "Why twice?");
    // One more is being written as the window goes.
    app.click("change-line 3");
    app.click("change comment");
    app.ask("commit And this");
    see(&mut app, "change save ");
    drop(app);
    let mut app = window(&host, "quiet");
    app.ask("review-changes");
    see(&mut app, "change-note 0 ");
    assert!(app.scene().contains("Why twice?"), "{}", app.scene());
    app.click("change-line 3");
    app.click("change comment");
    // What was typed is in the field: it can be saved as it is.
    see(&mut app, "change save ");
    app.click("change save");
    app.click("notes-head send");
    takes(&mut app, &host, &codex, &["notes.txt", "Why twice?", "And this"]);
    // The window writes down that they went once it is told so.
    until(|| !app.scene().contains("notes-head send "));
    drop(app);
    // Sent, they are still on their lines for the next window, until
    // they are resolved; none waits to be sent.
    let mut app = window(&host, "quiet");
    app.ask("review-changes");
    see(&mut app, "change-note 1 ");
    assert!(!app.scene().contains("notes-head send "), "{}", app.scene());
}

#[test]
fn where_no_agent_works_a_new_one_starts_in_the_folder_with_the_words_in_its_prompt() {
    let host = Client::new();
    project(&host);
    let mut app = window(&host, "quiet");
    note(&mut app, "Start here");
    assert_eq!(app.menu_from("notes-head send"), ["New Terminal with Codex", "Copy Notes as Text"]);
    app.choose("New Terminal with Codex");
    takes(&mut app, &host, "2", &["notes.txt", "Start here"]);
    uncovered(&mut app, "2");
    assert_eq!(host.ok(&["projects", "list"]).matches(r#""terminals":[1,2]"#).count(), 1);
    assert!(host.ok(&["read", "1"]).trim().is_empty());
    kept_its_notes(&mut app);
}

#[test]
fn an_agent_that_waits_for_an_answer_comes_to_the_front_and_gets_no_words_until_it_has_it() {
    let host = Client::new();
    project(&host);
    let codex = agent(&host, "Codex", "blocked:kind=permission");
    let mut app = window(&host, "waiting");
    note(&mut app, "Not an approval");
    app.click("notes-head send");
    uncovered(&mut app, &codex);
    see(&mut app, "opening failed ");
    // Return first, as a person does who reads what the line says.
    send_key(&mut app, 0x24, 0);
    assert_eq!(given(&host, &codex), "", "words or a Return reached a question for a permission");
    send_key(&mut app, 0x35, 0);
    app.ask("commit y");
    until(|| given(&host, &codex) == "y");
    app.ask("review-changes");
    see(&mut app, "change-note 0 ");
}

#[test]
fn lines_chosen_in_a_file_go_to_the_agent_with_their_place() {
    let host = Client::new();
    project(&host);
    let codex = agent(&host, "Codex", "idle");
    let mut app = window(&host, "quiet");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 2 ");
    let [x, y, _, h] = rect_of(&app.scene(), "file-line 2 ");
    app.ask(&format!("click {} {}", x + 9, y + h / 2));
    // The button names the one agent of the workspace.
    see(&mut app, " Ask Codex\n");
    app.click("file ask");
    takes(&mut app, &host, &codex, &["notes.txt:2", "Second"]);
    assert!(!given(&host, &codex).contains("First"), "{}", given(&host, &codex));
    uncovered(&mut app, &codex);
    // The file waits in its tab.
    app.click("file-tab notes.txt");
    see(&mut app, "files-lines 2 2 ");
}

#[test]
fn a_file_beside_the_terminal_stays_beside_the_agent_it_gave_its_lines_to() {
    let host = Client::new();
    project(&host);
    let codex = agent(&host, "Codex", "idle");
    let mut app = window(&host, "quiet");
    app.ask("resize 1460 840");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 1 ");
    app.dock_file(true);
    see(&mut app, "file-divider right ");
    // The button to ask shows where lines are chosen.
    let [x, y, _, h] = rect_of(&app.scene(), "file-line 1 ");
    app.ask(&format!("click {} {}", x + 9, y + h / 2));
    app.click("file ask");
    takes(&mut app, &host, &codex, &["notes.txt:1", "First"]);
    see(&mut app, &format!("\npane {codex} "));
    see(&mut app, "file-divider right ");
    app.ask("commit  go on");
    until(|| given(&host, &codex).ends_with(" go on"));
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "First\nSecond\nThird\n");
    assert!(app.scene().contains("files-lines 1 1 4 false"), "{}", app.scene());
}

#[test]
fn notes_on_another_computers_files_go_to_the_agent_there() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        project(host);
        assert_eq!(agent(host, "Codex", "idle"), "2");
    }
    pair.there.ok(&["focus", "1"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some() && app.scene().contains("\npane 1 "));
    note(&mut app, "On studio");
    app.click("notes-head send");
    takes(&mut app, &pair.there, "2", &["notes.txt", "On studio"]);
    uncovered(&mut app, "2");
    assert_eq!(given(&pair.here, "2"), "");
}

/// Writes a note on line `line` of the file in front.
#[track_caller]
pub(super) fn file_note(app: &mut App, line: usize, text: &str) {
    choose_line(app, line);
    app.click("file addnote");
    see(app, "\nfile-note-writing ");
    app.ask(&format!("commit {text}"));
    app.click("file savenote");
    see(app, &format!("\nfile-note {line}-{line} "));
}

/// Chooses a line of the file in front, for what can be done with it.
#[track_caller]
pub(super) fn choose_line(app: &mut App, line: usize) {
    // The lines under a card just made move down with it: the press goes
    // where the line stays, and again until the line is the one chosen.
    let deadline = patience();
    loop {
        let at = rect_of(&app.scene(), &format!("file-line {line} "));
        std::thread::sleep(std::time::Duration::from_millis(100));
        let [x, y, w, h] = rect_of(&app.scene(), &format!("file-line {line} "));
        if at == [x, y, w, h] {
            app.ask(&format!("click {} {}", x + 9, y + h / 2));
            let chosen = std::time::Instant::now() + std::time::Duration::from_secs(1);
            while std::time::Instant::now() < chosen && !app.scene().contains(&format!("\nfiles-lines {line} {line} ")) {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if app.scene().contains(&format!("\nfiles-lines {line} {line} ")) {
                break;
            }
        }
        assert!(std::time::Instant::now() < deadline, "line {line} is never chosen: {}", app.scene());
    }
    see(app, "\nfile addnote ");
}

/// The notes on lines of the file in front, by their lines, their state
/// (open, sent, resolved, folded) and their words.
pub(super) fn file_notes(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let notes = scene.lines().filter_map(|line| line.strip_prefix("file-note ")).filter(|line| !line.starts_with("writing"));
    notes.map(|line| {
        let mut parts = line.split(' ');
        let lines = parts.next().unwrap_or_default();
        format!("{lines} {}", parts.skip(5).collect::<Vec<_>>().join(" "))
    }).collect()
}

/// The words of the card that says notes were sent, while it shows.
pub(super) fn sent_card(app: &mut App) -> Option<String> {
    let scene = app.scene();
    scene.lines().find_map(|line| line.strip_prefix("notes-sent ")).map(|line| line.split(' ').skip(4).collect::<Vec<_>>().join(" "))
}

/// Waits until the agent was given `pastes` pastes in all.
#[track_caller]
pub(super) fn pasted(host: &Client, id: &str, pastes: usize) -> String {
    let deadline = patience();
    loop {
        let given = given(host, id);
        if given.matches("\x1b[201~").count() >= pastes {
            return given;
        }
        assert!(std::time::Instant::now() < deadline, "{id} has {given:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn notes_on_lines_reach_the_agent_stay_sent_on_their_lines_and_undo_makes_them_wait_again() {
    let host = Client::new();
    project(&host);
    let codex = agent(&host, "Codex", "idle");
    let mut app = window(&host, "quiet");
    note(&mut app, "Why this line?");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 3 ");
    file_note(&mut app, 2, "Why second?");
    file_note(&mut app, 3, "And third");
    see(&mut app, "file-notes-waiting 3\n");
    // The head names the agent; its one press sends.
    see(&mut app, "\nnotes-head send ");
    assert!(app.scene().contains(" Send 3 Notes to Codex\n") && app.scene().contains(" Notes 3\n"), "{}", app.scene());
    app.click("file notessend");
    // One paste with every note, and no Return.
    takes(&mut app, &host, &codex, &["Why this line?", "notes.txt#2", "> Second", "Why second?", "notes.txt#3", "> Third", "And third"]);
    assert!(!given(&host, &codex).contains('\r'), "{:?}", given(&host, &codex));
    uncovered(&mut app, &codex);
    until(|| sent_card(&mut app).is_some());
    assert_eq!(sent_card(&mut app).as_deref(), Some("3 notes added to the message"));
    // Undo, within its time: each note waits to be sent again.
    app.click("button notes-sent-undo");
    assert_eq!(sent_card(&mut app), None);
    app.click("file-tab notes.txt");
    see(&mut app, "file-note 3-3 ");
    assert_eq!(file_notes(&mut app), ["2-2 open Why second?", "3-3 open And third"]);
    see(&mut app, "file-notes-waiting 3\n");
    // Sent again and left: they stay on their lines, sent, and none waits.
    app.click("file notessend");
    assert_eq!(pasted(&host, &codex, 2).matches("Why second?").count(), 2);
    until(|| sent_card(&mut app).is_some());
    let shown = std::time::Instant::now();
    let deadline = shown + std::time::Duration::from_secs(9);
    while sent_card(&mut app).is_some() {
        assert!(std::time::Instant::now() < deadline, "the card stays: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(shown.elapsed() >= std::time::Duration::from_secs(5), "{:?}", shown.elapsed());
    app.click("file-tab notes.txt");
    see(&mut app, "file-note 3-3 ");
    assert_eq!(file_notes(&mut app), ["2-2 sent Why second?", "3-3 sent And third"]);
    assert!(!app.scene().contains("file-notes-waiting") && !app.scene().contains("notes-head send"), "{}", app.scene());
    // Resolved, one folds to a line and leaves the count.
    app.click("file resolvenote(2)");
    see(&mut app, " Notes 2\n");
    assert_eq!(file_notes(&mut app), ["2-2 sent Why second?", "3-3 resolved folded And third"]);
    // As they are for the next window.
    drop(app);
    let mut app = window(&host, "quiet");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-note 3-3 ");
    assert_eq!(file_notes(&mut app), ["2-2 sent Why second?", "3-3 resolved folded And third"]);
    app.ask("review-changes");
    see(&mut app, "change-note 0 ");
}

#[test]
fn a_narrow_files_head_keeps_send_and_its_menu_has_the_list_of_notes() {
    let host = Client::new();
    project(&host);
    let codex = agent(&host, "Codex", "idle");
    let mut app = window(&host, "quiet");
    note(&mut app, "Why this line?");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "\nfile noteslist ");
    let scene = app.scene();
    assert!(scene.contains(" Send 1 Note to Codex\n") && scene.contains(" Notes 1\n"), "{scene}");
    app.click("file more");
    assert!(app.menu().iter().all(|row| row != "Notes…" && !row.starts_with("Send ")), "{:?}", app.menu());
    // In the narrowest window Send says less, and the list is a press
    // further away.
    app.ask("resize 320 700");
    until(|| !app.scene().contains("\nfile noteslist "));
    see(&mut app, " Send 1 Note\n");
    let [x, y, w, h] = rect_of(&app.scene(), "file notessend ");
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    until(|| app.ask("tip").trim() == "ok Send 1 Note to Codex");
    app.click("file more");
    assert!(app.menu().iter().all(|row| !row.starts_with("Send ")), "{:?}", app.menu());
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" Notes… | 1")), "{scene}");
    app.choose("Notes…");
    until(|| app.menu().iter().any(|row| row.starts_with("notes.txt")));
    let row = app.menu().into_iter().find(|row| row.starts_with("notes.txt")).unwrap();
    app.choose(&row);
    // It leads to where the note is written, whose head sends it as well.
    see(&mut app, "\nchange-note ");
    app.click("notes-head send");
    takes(&mut app, &host, &codex, &["Why this line?"]);
}

#[test]
fn a_note_on_the_diff_goes_from_a_file_with_those_of_the_files_and_only_what_waits_goes() {
    let host = Client::new();
    project(&host);
    let codex = agent(&host, "Codex", "idle");
    let mut app = window(&host, "quiet");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 3 ");
    for (line, words) in [(1, "One"), (2, "Two"), (3, "Three")] {
        file_note(&mut app, line, words);
    }
    app.click("file notessend");
    takes(&mut app, &host, &codex, &["One", "Two", "Three"]);
    until(|| sent_card(&mut app).as_deref() == Some("3 notes added to the message"));
    // Later, a note on the diff, sent from the file: it goes alone, as the
    // others were sent already, and the card says so.
    note(&mut app, "Only the diff");
    app.click("file-tab notes.txt");
    see(&mut app, "file-notes-waiting 1\n");
    app.click("file notessend");
    let given = pasted(&host, &codex, 2);
    let second = given.rsplit("\x1b[200~").next().unwrap_or_default();
    assert!(second.contains("Only the diff") && !second.contains("Two"), "{second:?}");
    until(|| sent_card(&mut app).as_deref() == Some("1 note added to the message"));
}

#[test]
fn notes_for_a_new_agent_that_starts_as_a_chat_leave_only_once_they_are_in_its_field() {
    let host = Client::new();
    project(&host);
    // Codex as a chat of its own, whose server takes its time to come.
    install_in(&host, ".local/bin/codex", include_str!("../chat/shared.pl"));
    std::fs::write(host.0.join("codex-slow"), "").unwrap();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "agents-open-as = chat\n").unwrap();
    let mut app = window(&host, "quiet");
    // Once the computer said that Codex can be a chat there.
    until(|| {
        app.new_tab();
        app.scene().contains("\npicker-open-as chat ")
    });
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 2 ");
    // Beside the Terminals, in front while the agent starts, and wide
    // enough for its Send.
    app.ask("resize 2000 900");
    app.dock_file(true);
    see(&mut app, "\nfile-divider right ");
    file_note(&mut app, 2, "Why second?");
    // No agent runs here: Send offers where the notes may go.
    see(&mut app, " Send 1 Note to…\n");
    assert_eq!(app.menu_from("file notessend"), ["New Chat with Codex", "Copy Notes as Text"]);
    app.choose("New Chat with Codex");
    let deadline = patience();
    let waits = |app: &mut App, done: &dyn Fn(&str) -> bool| loop {
        let scene = app.scene();
        if done(&scene) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{}\n{}", host.ok(&["layout"]), scene);
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    // Its chat is made beside the file, and its server comes three seconds
    // later.
    waits(&mut app, &|scene| scene.contains("\ntalk-composer 2 "));
    assert!(app.scene().contains("\nfile-divider right "), "{}", app.scene());
    let asked = || std::fs::read_to_string(host.0.join("codex.log")).is_ok_and(|log| log.lines().any(|line| !line.starts_with("argv") && !line.starts_with("cwd")));
    waits(&mut app, &|scene| scene.contains("\nnotes-sent ") || asked());
    // Said as it is: in the field, not sent.
    until(|| sent_card(&mut app).as_deref() == Some("1 note added to the message"));
    std::thread::sleep(std::time::Duration::from_secs(1));
    // Off their cards only with the words in the chat's field, for the
    // person to read and send.
    let scene = app.scene();
    let field = scene.lines().find(|l| l.starts_with("talk-composer ")).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).unwrap_or_default();
    assert!(field.contains("Why second?") && field.contains("notes.txt#2"), "{field:?}\n{scene}");
}

#[test]
fn notes_on_a_file_go_to_an_agent_in_its_own_program_that_tells_no_status() {
    let host = Client::new();
    project(&host);
    install_in(&host, ".local/quiet/codex", QUIET_AGENT);
    let program = host.0.join(".local/quiet/codex");
    let out = host.command(&["open", "--tab", "--", program.to_str().unwrap(), "Typed Codex"]).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let codex = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    until(|| host.0.join(format!("given-{codex}")).exists());
    let mut app = window(&host, "quiet");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 2 ");
    file_note(&mut app, 2, "Why second?");
    // It is the workspace's one agent: the words go to it, in its prompt,
    // and the note is marked sent only then.
    see(&mut app, " Send 1 Note to Codex\n");
    app.click("file notessend");
    let given = pasted(&host, &codex, 1);
    assert!(given.contains("notes.txt#2") && given.contains("Why second?") && !given.contains('\r'), "{given:?}");
    until(|| sent_card(&mut app).as_deref() == Some("1 note added to the message"));
}

/// A second workspace in the project's folder, with a Codex typed in its
/// shell, Terminal 2. What the person called the workspace is its name.
fn second_look(host: &Client) {
    let list = host.ok(&["projects", "list"]);
    let orbit = list.split(r#""id":""#).nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_owned();
    let shared = host.ok(&["projects", "share", &orbit, "Second look"]);
    assert!(shared.contains(r#""terminal":2}"#), "{shared}");
    let program = host.0.join(".local/bin/codex");
    host.ok(&["write", "2", &format!("'{}' 'Typed Codex' idle\r", program.display())]);
    until(|| host.ok(&["status"]).lines().any(|line| line.starts_with("2\t")));
}

#[test]
fn notes_on_a_file_are_offered_to_an_agent_of_another_workspace_in_its_folder_and_reach_it() {
    let host = Client::new();
    project(&host);
    second_look(&host);
    let mut app = window(&host, "quiet");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 2 ");
    file_note(&mut app, 2, "Why second?");
    assert_eq!(app.menu_from("file notesmore"), ["Codex · Second look", "New Terminal with Codex", "Copy Notes as Text"]);
    app.choose("Codex · Second look");
    takes(&mut app, &host, "2", &["notes.txt#2", "Why second?"]);
    until(|| sent_card(&mut app).as_deref() == Some("1 note added to the message"));
}

/// The window comes back by itself for the next look at the file in front:
/// once for each, however often something else woke it meanwhile. Every wake
/// set a moment of its own for that, and each of those one more, round after
/// round, for as long as the file was in front.
#[test]
fn a_window_is_woken_once_for_each_look_at_the_file_in_front() {
    use super::own_window::woken;
    let host = Client::new();
    project(&host);
    let mut app = window(&host, "quiet");
    app.ask("focus in");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 2 ");
    // Something else has a word for it a hundred times a second.
    let busy = host.0.join("busy");
    std::fs::write(&busy, "").unwrap();
    app.ask(&format!("job {}", busy.display()));
    std::thread::sleep(std::time::Duration::from_secs(5));
    std::fs::remove_file(&busy).unwrap();
    // What was set up to then has gone off after one look more.
    std::thread::sleep(std::time::Duration::from_millis(2500));
    let before = woken(&mut app, 1);
    std::thread::sleep(std::time::Duration::from_millis(4500));
    let wakes = woken(&mut app, 1) - before - 1;
    assert!(wakes < 40, "woken {wakes} times in 4.5 seconds, for two looks");
}

/// Either workspace can have a window of its own. The one with the agent comes
/// forward with the notes in its prompt, and what is said of them, with Undo;
/// the one they were written in hears of both.
#[test]
fn notes_for_an_agent_in_another_window_are_given_to_it_there() {
    use super::own_window::{comes_forward, listed, named, open, rests, within, woken};
    let given = |agent_apart: bool| {
        let host = Client::new();
        project(&host);
        second_look(&host);
        let mut app = window(&host, "quiet");
        let holds = if agent_apart { named(&host, "Second look") } else { format!("workspace {}", listed(&host, "Orbit", "id")) };
        let own = open(&mut app, &holds);
        let (written, agent) = if agent_apart { (1, own) } else { (own, 1) };
        within(&mut app, written, |app| {
            app.show_files("file notes.txt");
            app.click("explorer-file notes.txt");
            see(app, "file-line 2 ");
            file_note(app, 2, "Why second?");
            assert_eq!(app.menu_from("file notesmore"), ["Codex · Second look", "New Terminal with Codex", "Copy Notes as Text"]);
            app.choose("Codex · Second look");
        });
        comes_forward(&mut app, agent, "2");
        within(&mut app, agent, |app| {
            takes(app, &host, "2", &["notes.txt#2", "Why second?"]);
            until(|| sent_card(app).as_deref() == Some("1 note added to the message"));
        });
        until(|| within(&mut app, written, file_notes) == ["2-2 sent Why second?"]);
        let before = rests(&mut app, written);
        if !within(&mut app, agent, |app| app.answer("click-on button notes-sent-undo")).starts_with("ok") {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        if woken(&mut app, written) <= before + 1 {
            return false;
        }
        assert_eq!(within(&mut app, written, file_notes), ["2-2 open Why second?"]);
        true
    };
    for agent_apart in [true, false] {
        // Undo is there for six seconds, and the other window hears of it at
        // once. A busy computer makes a go late, what Moonship does every one.
        assert!(comes(|| given(agent_apart)), "no go took them back in time, or the window they were written in never heard of it by itself");
    }
}

/// One that Ctrl-Z stopped is there, and given no words: they would wait at
/// its shell's prompt. Once `fg` brings it back it is the agent here again.
#[test]
fn an_agent_its_shell_holds_stopped_is_offered_no_words_until_fg_brings_it_back() {
    let host = Client::new();
    project(&host);
    install_in(&host, ".local/stop/codex", "#!/bin/sh\nprintf '\\033]2;Codex\\007\\033]7501;state=idle:app=codex\\007'\nwhile read x; do :; done\n");
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(host.0.join("Orbit")).output().unwrap();
    let shell = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    host.ok(&["write", &shell, &format!("'{}'\r", host.0.join(".local/stop/codex").display())]);
    until(|| host.ok(&["status"]).lines().any(|line| line.starts_with(&format!("{shell}\t"))));
    let mut app = window(&host, "quiet");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 2 ");
    let [x, y, _, h] = rect_of(&app.scene(), "file-line 2 ");
    app.ask(&format!("click {} {}", x + 9, y + h / 2));
    see(&mut app, " Ask Codex\n");
    host.ok(&["write", &shell, "\u{1a}"]);
    see(&mut app, " Ask an agent\n");
    // Whom to ask is offered under the button that was pressed: the one
    // drawn under the pointer.
    let (x, y) = app.center_of("file ask");
    app.ask(&format!("mouse move 0 {x} {y}"));
    app.ask(&format!("frame {}", host.0.join("over.png").display()));
    assert_eq!(app.menu_from("file ask"), ["New Codex"]);
    host.ok(&["write", &shell, "fg\r"]);
    see(&mut app, " Ask Codex\n");
}
