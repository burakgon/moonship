//! Files and words dropped on the row of a conversation: it opens with them
//! in its field, on whichever computer it is, and nothing is sent.
use super::closing::toasts;
use super::onward::talk;
use super::own_window::main_window;
use super::talking::{DONE, play, play_in};
use super::*;

/// Drops something in the middle of what the window calls so.
fn drop_on(app: &mut App, what: &str, item: &str) {
    until(|| app.scene().contains(&format!("\n{what} ")));
    let [x, y, w, h] = rect_of(&app.scene(), &format!("{what} "));
    app.ask(&format!("drop {} {}\t{item}", x + w / 2, y + h / 2));
}

/// The field of a chat as the window tells it.
fn field(app: &mut App, id: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(&format!("talk-composer {id} "))).unwrap_or_default().to_owned()
}

#[test]
fn a_file_dropped_on_the_row_of_a_chat_opens_it_with_the_file_in_its_field() {
    let host = Client::new();
    let chat = play(&host, DONE);
    let other = talk(&host, "Atlas", "First look");
    let mut app = main_window(&host, &other);
    let notes = host.0.join("notes.txt");
    std::fs::write(&notes, "the steps\n").unwrap();
    drop_on(&mut app, &format!("agent local.{chat}"), &format!("file:{}", notes.display()));
    see(&mut app, &format!("\npane {chat} "));
    until(|| field(&mut app, &chat).contains(" | files notes.txt"));
    // Words are at the prompt of one in its Terminal, and wait for Return.
    drop_on(&mut app, &format!("agent local.{other}"), "text:Look at this");
    see(&mut app, &format!("\npane {other} "));
    until(|| host.ok(&["read", &other]).contains("Look at this"));
    // A project takes none, and the one in front gets none of it.
    drop_on(&mut app, "heading local.Atlas", "text:not for you");
    until(|| toasts(&mut app) == ["Drop it on the row of a conversation, or in its field."]);
    app.still();
    assert!(!host.ok(&["read", &other]).contains("not for you"));
    // What was written in the chat before is there still.
    app.click(&format!("agent local.{chat}"));
    see(&mut app, &format!("\npane {chat} "));
    until(|| field(&mut app, &chat).contains(" | files notes.txt"));
}

#[test]
fn on_a_row_of_another_computer_too() {
    let pair = Pair::new();
    let folder = pair.there.0.join("Comet");
    std::fs::create_dir_all(&folder).unwrap();
    let chat = play_in(&pair.there, &folder, DONE);
    let here = talk(&pair.here, "Orbit", "First look");
    let mut app = main_window(&pair.here, &here);
    let notes = pair.here.0.join("notes.txt");
    std::fs::write(&notes, "the steps\n").unwrap();
    drop_on(&mut app, &format!("agent studio.{chat}"), &format!("file:{}", notes.display()));
    until(|| agent_row(&mut app, &format!("studio.{chat}")).is_some_and(|row| row.contains(" front ")));
    until(|| field(&mut app, &chat).contains(" | files notes.txt"));
    assert!(!pair.here.ok(&["read", &here]).contains("notes.txt"));
}
