//! A conversation without a project that turns into one: where it is offered,
//! the page it asks on, what the press does and how it is taken back.
use super::beginning::{chats, github};
use super::starting::{ESCAPE, RETURN, half_is, new_card, note_of, orbit, page_line, pick, take, words};
use super::*;

/// Has the chats on `host` work in the home folder as Claude Code does: it was
/// told to trust that folder, and keeps its conversations by their folders.
/// Told `makes FOLDER FILE`, the stand-in makes a folder with Git, and a file
/// beside it.
pub(super) fn works_at_home(host: &Client) {
    let home = host.0.canonicalize().unwrap();
    std::fs::write(home.join("own-folders"), "").unwrap();
    std::fs::write(home.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, home.display())).unwrap();
}

/// A window with Orbit in it, and a chat without a project in the home folder
/// that was told `says`.
#[track_caller]
fn chat_at_home(host: &Client, says: &str) -> App {
    github(host, &[]);
    let mut app = orbit(host);
    chats(host);
    works_at_home(host);
    chat_without_a_project(&mut app, says);
    app
}

/// Begins a chat without a project in the home folder that is told `says`,
/// and waits for its answer.
#[track_caller]
pub(super) fn chat_without_a_project(app: &mut App, says: &str) {
    app.ask("command 350"); // New Work without a Project…
    until(|| half_is(app, "home", "holds"));
    pick(app, "agent", "As a Chat");
    app.ask(&format!("commit {says}"));
    app.ask(RETURN);
    see(app, "\ntalk-composer ");
    until(|| rests(app));
}

/// Whether the agent of the chat in front has answered, and works no more.
fn rests(app: &mut App) -> bool {
    let scene = app.scene();
    scene.contains("\ntalk-text ") && scene.lines().any(|line| line.starts_with("talk-state ") && line.contains(" 0 0 0 0 quiet "))
}

/// A row of the chat in front by its kind, as a press names it.
fn row_of(app: &mut App, kind: &str) -> Option<String> {
    app.scene().lines().find_map(|line| Some(format!("{kind} {}", line.strip_prefix(kind)?.strip_prefix(' ')?.split(' ').next()?)))
}

/// Presses the button under the turn that made a folder.
#[track_caller]
pub(super) fn press_becomes(app: &mut App) {
    see(app, "\ntalk-becomes ");
    let row = row_of(app, "talk-becomes").unwrap();
    app.click(&row);
    see(app, "\nnew-workspace page ");
}

/// The line of a chat that says where it goes on.
pub(super) fn goes_on(app: &mut App) -> Option<String> {
    app.scene().lines().filter(|line| line.starts_with("talk-told ")).find_map(|line| Some(line.split_once(" Goes on in ")?.1.to_owned()))
}

fn saved(host: &Client) -> String {
    host.ok(&["projects", "list"]).split_once(r#""temps":["#).unwrap().0.to_owned()
}

/// What its agent made is offered under the turn that made it, as it is. The
/// folder is asked about in the conversation; a yes takes the conversation
/// there, whole, and Undo brings it back to where it was.
#[test]
fn a_chat_turns_the_folder_its_agent_made_into_a_project_and_back() {
    let host = Client::new();
    let mut app = chat_at_home(&host, "makes photo-names rename.py");
    let terminal = host.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).next_back().unwrap().to_owned();
    let before = saved(&host);
    press_becomes(&mut app);
    // Two kinds of the three, and the conversation in place of the words.
    let kinds = |app: &mut App| app.scene().lines().filter_map(|line| line.strip_prefix("new-kind ")).map(|line| line.split(' ').next().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(kinds(&mut app), ["existing", "new"]);
    until(|| start_says(&mut app) == "Turn into Project");
    assert_eq!((page_line(&mut app, "new-lead page").as_deref(), note_of(&mut app)), (Some("photo-names"), Some(("plain".into(), "Made in this conversation. It becomes a project as it is.".into()))), "{}", app.scene());
    assert!(page_line(&mut app, "new-goes page").is_some_and(|line| line.ends_with(" | The whole conversation goes along.")) && !app.scene().contains("\nnew-words field "), "{}", app.scene());
    // Cancel leads back, and nothing was done.
    app.click("button cancel");
    until(|| !app.scene().contains("\nnew-workspace page ") && app.scene().contains("\ntalk-becomes "));
    press_becomes(&mut app);
    until(|| start_says(&mut app) == "Turn into Project");
    app.ask(RETURN);
    see(&mut app, "\ntalk-card choice-trust ");
    // Nothing is a project before the yes.
    assert!(!saved(&host).contains("/photo-names\"") && saved(&host).matches(r#"{"id":"#).count() == before.matches(r#"{"id":"#).count(), "{before} {}", saved(&host));
    assert!(!app.scene().contains("\nnew-workspace page "), "{}", app.scene());
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click("talk-card choice-trust");
    until(|| app.row("local.photo-names").is_some_and(|row| row.front && row.terminal == terminal) || app.scene().lines().any(|line| line.starts_with(&format!("agent local.{terminal} "))));
    until(|| goes_on(&mut app).is_some_and(|says| says.starts_with("~/photo-names. rename.py stayed in ~.")));
    assert!(saved(&host).contains("/photo-names\"") && app.scene().contains("Made photo-names."), "{}", app.scene());
    let undo = app.scene().lines().find_map(|line| line.strip_prefix("talk-told-button ").filter(|line| line.ends_with(" Undo"))).map(|line| line.split(' ').next().unwrap().to_owned()).unwrap();
    app.click(&format!("talk-told-button {undo}"));
    until(|| goes_on(&mut app).is_none() && app.scene().contains("\ntalk-becomes ") && app.row("local.photo-names").is_none());
    assert!(!saved(&host).contains("/photo-names\"") && host.0.join("photo-names").is_dir());
}

/// One that made nothing has it in its menu. It can go to a project that is
/// there; what was half written on New Work is not touched by that page, and
/// Esc leads back to the conversation.
#[test]
fn a_chat_goes_to_a_project_there_is_and_what_was_half_written_stays() {
    let host = Client::new();
    let mut app = chat_at_home(&host, "hello");
    // Its agent works in Orbit already, so nobody is asked about it.
    let home = host.0.canonicalize().unwrap();
    std::fs::write(home.join(".claude.json"), format!(r#"{{"projects":{{"{0}":{{"hasTrustDialogAccepted":true}},"{0}/Orbit":{{"hasTrustDialogAccepted":true}}}}}}"#, home.display())).unwrap();
    assert!(!app.scene().contains("\ntalk-becomes "), "{}", app.scene());
    let chat = row_of(&mut app, "talk-state").unwrap().split(' ').next_back().unwrap().to_owned();
    app.click("project-new local.Orbit");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    app.ask("commit Half written");
    app.ask(ESCAPE);
    until(|| !app.scene().contains("\nnew-workspace page "));
    app.click(&format!("agent local.{chat}"));
    see(&mut app, "\ntalk-composer ");
    app.menu_of(&format!("agent local.{chat}"));
    app.choose("Turn into Project…");
    until(|| app.scene().contains("\nnew-workspace page ") && start_says(&mut app) == "next Name It");
    // No name is made up for it, and Esc leads back.
    assert_eq!(page_line(&mut app, "new-lead page").as_deref(), Some(""), "{}", app.scene());
    app.ask(ESCAPE);
    until(|| !app.scene().contains("\nnew-workspace page ") && app.scene().contains("\ntalk-composer "));
    app.menu_of(&format!("agent local.{chat}"));
    app.choose("Turn into Project…");
    see(&mut app, "\nnew-workspace page ");
    app.click("new-kind existing");
    until(|| start_says(&mut app) == "next Choose a Project");
    take(&mut app, "Orbit");
    until(|| start_says(&mut app) == "Move to It" && half_is(&mut app, "folder", "holds"));
    app.ask(RETURN);
    until(|| goes_on(&mut app).as_deref() == Some("~/Orbit") && app.row("local.Orbit").is_some_and(|row| row.front && row.terminal == chat));
    // A tab of the project's own row, and nothing is without a project.
    assert!(!app.scene().contains("\nheading local.No_Project ") && app.scene().contains("\ntalk-text "), "{}", app.scene());
    // New Work has what was written for Orbit, and nothing of this.
    new_card(&mut app);
    assert_eq!((page_of(&mut app).as_deref(), words(&mut app).as_str()), (Some("Orbit"), "Half written"), "{}", app.scene());
}

/// One of another computer has it in the menu of its row while something of
/// this one is in front. A press goes there first, and asks what it asks of
/// any other.
#[test]
fn a_conversation_of_another_computer_turns_from_the_menu_of_its_row() {
    let pair = Pair::new();
    github(&pair.there, &[]);
    chats(&pair.there);
    works_at_home(&pair.there);
    let mut app = computers::both(&pair);
    app.back_to("studio.Atlas");
    see(&mut app, "active-computer studio ");
    chat_without_a_project(&mut app, "makes photo-names rename.py");
    let chat = row_of(&mut app, "talk-state").unwrap().split(' ').next_back().unwrap().to_owned();
    app.back_to("local.Atlas");
    see(&mut app, "active-computer local ");
    let row = format!("agent studio.{chat}");
    assert_eq!(app.menu_of(&row)[..4], ["Open", "Rename…", "Name It from What Was Said", "Turn into Project…"]);
    app.choose("Turn into Project…");
    see(&mut app, "active-computer studio ");
    until(|| app.scene().contains("\nnew-workspace page ") && start_says(&mut app) == "Turn into Project");
    assert_eq!(page_line(&mut app, "new-lead page").as_deref(), Some("photo-names"), "{}", app.scene());
    // Esc stays with it, and nothing was done.
    app.ask(ESCAPE);
    until(|| !app.scene().contains("\nnew-workspace page ") && app.scene().contains("\ntalk-becomes "));
    assert!(!saved(&pair.there).contains("/photo-names\""), "{}", saved(&pair.there));
    // While its agent works the row says for what it waits.
    app.ask("commit wait for me");
    app.ask(RETURN);
    app.back_to("local.Atlas");
    see(&mut app, "active-computer local ");
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("{row} ")) && line.contains(" working ")));
    app.menu_of(&row);
    let turns = |app: &mut App| app.scene().lines().find(|line| line.starts_with("menu-row ") && line.contains("Turn into Project…")).map(str::to_owned);
    until(|| turns(&mut app).is_some());
    let line = turns(&mut app).unwrap();
    assert!(line.contains("off Turn into Project…") && line.ends_with("| When it is done"), "{line}");
}

/// A shell has no conversation to ask about: its folder is a project at once.
#[test]
fn a_shell_without_a_project_turns_its_folder_into_one_at_once() {
    let host = Client::new();
    let mut app = orbit(&host);
    std::fs::create_dir(host.0.join("Notes")).unwrap();
    host.ok(&["projects", "temp", host.0.join("Notes").to_str().unwrap()]);
    until(|| app.scene().lines().any(|line| line.starts_with("temp local.")));
    let row = app.scene().lines().find_map(|line| line.strip_prefix("temp local.")).map(|line| line.split(' ').next().unwrap().to_owned()).unwrap();
    app.menu_of(&format!("temp local.{row}"));
    app.choose("Turn into Project…");
    until(|| app.row("local.Notes").is_some() && !app.scene().contains("\ntemp local."));
    assert!(saved(&host).contains("/Notes\"") && !app.scene().contains("\nnew-workspace page "), "{}", app.scene());
}
