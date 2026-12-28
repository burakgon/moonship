//! What the row of a chat says of it: that words wait in its field, how many of
//! its sub-agents are at work, and who they are; and what a project says of new
//! work that was never started.
use super::onward::talk;
use super::own_window::main_window;
use super::starting::{ESCAPE, RETURN, new_card, orbit, words};
use super::talking::{DONE, play, play_in};
use super::temp::tip;
use super::*;

/// The rows that say so, of all computers: what they are, and what follows
/// where they stand.
fn say(app: &mut App, what: &str) -> Vec<String> {
    let scene = app.scene();
    let rows = scene.lines().filter_map(|line| line.strip_prefix(what)?.strip_prefix(' '));
    rows.map(|row| row.split(' ').enumerate().filter(|(at, _)| !(1..=4).contains(at)).map(|(_, word)| word).collect::<Vec<_>>().join(" ")).collect()
}

/// One whose person went on with something else keeps a pencil until its field
/// is empty: also on another computer, where nobody of this window wrote it.
#[test]
fn words_never_sent_mark_the_row_of_their_chat() {
    let pair = Pair::new();
    let chat = play(&pair.here, DONE);
    let other = talk(&pair.here, "Atlas", "First look");
    let folder = pair.there.0.join("Comet");
    std::fs::create_dir_all(&folder).unwrap();
    let there = play_in(&pair.there, &folder, DONE);
    let mut app = main_window(&pair.here, &chat);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    app.ask("commit And the tests");
    until(|| pair.here.ok(&["list", "rows"]).contains(&format!(r#"{{"terminal":{chat},"draft":true,"agents":0}}"#)));
    // In front it is in sight itself.
    app.still();
    assert_eq!(say(&mut app, "row-draft"), Vec::<String>::new());
    app.click(&format!("agent local.{other}"));
    until(|| say(&mut app, "row-draft") == [format!("local.{chat}")]);
    pair.there.ok(&["list", "chat", &there, "draft"]);
    until(|| say(&mut app, "row-draft").contains(&format!("studio.{there}")));
    app.click(&format!("agent local.{chat}"));
    until(|| say(&mut app, "row-draft") == [format!("studio.{there}")]);
    // Taken out again, there is nothing to come back to.
    let select_all = if cfg!(target_os = "linux") { super::talking::CONTROL } else { super::talking::COMMAND };
    super::talking::press(&mut app, 0x0, select_all, ["a", "a", "A"]);
    super::talking::press(&mut app, 0x33, 0, ["\u{7f}", "\u{7f}", "\u{7f}"]);
    until(|| !pair.here.ok(&["list", "rows"]).contains(&format!(r#""terminal":{chat},"#)));
    app.click(&format!("agent local.{other}"));
    see(&mut app, &format!("\npane {other} "));
    app.still();
    assert_eq!(say(&mut app, "row-draft"), [format!("studio.{there}")]);
}

/// New work that was written and not started marks its project once its page is
/// away, in the next window too; on its page and started it does not.
#[test]
fn new_work_never_started_marks_its_project() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    app.ask("commit Draw only what changed");
    app.still();
    assert_eq!(say(&mut app, "project-draft"), Vec::<String>::new());
    app.ask(ESCAPE);
    until(|| say(&mut app, "project-draft") == ["local.Orbit"]);
    until(|| tip(&mut app, "heading local.Orbit").contains("Draft of new work"));
    maybe_save_frame(&mut app, host.0.as_path(), "project-draft");
    drop(app);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| say(&mut app, "project-draft") == ["local.Orbit"]);
    new_card(&mut app);
    assert_eq!(words(&mut app), "Draw only what changed");
    app.still();
    assert_eq!(say(&mut app, "project-draft"), Vec::<String>::new());
    app.ask(RETURN);
    until(|| app.scene().lines().any(|line| line.starts_with("workspace local.Draw_only_what_changed ")));
    app.still();
    assert_eq!(say(&mut app, "project-draft"), Vec::<String>::new());
}

/// Two sub-agents at work and a question before one of them ends; the other
/// ends with the turn.
const TEAM: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Look through both","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0},{"id":"a1","kind":"step","turn":"i2","verb":"agent","title":"Asking a sub-agent","what":"Read the renderer","state":"doing"},{"id":"r1","kind":"step","in":"a1","turn":"i2","verb":"read","title":"Reading","what":"src/render.rs","state":"doing"},{"id":"a2","kind":"step","turn":"i2","verb":"agent","title":"Asking a sub-agent","what":"Read the parser","state":"doing"}]}
{"after":0,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":"cargo bench","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}
{"after":0,"hold":true,"set":[{"id":"a1","kind":"step","turn":"i2","verb":"agent","title":"Asked a sub-agent","what":"Read the renderer","state":"done"},{"id":"i4","kind":"ask","turn":"i2","of":"allow","title":"Run this command?","code":"cargo test","choices":[{"id":"allow","name":"Allow","main":true},{"id":"deny","name":"Don’t Allow","no":true}],"state":"open"}]}
{"after":0,"set":[{"id":"a2","kind":"step","turn":"i2","verb":"agent","title":"Asked a sub-agent","what":"Read the parser","state":"done"}]}
"#;

/// How many sub-agents work stands in the row of their chat while they do, in
/// front or not, on whichever computer it is.
#[test]
fn a_row_says_how_many_sub_agents_are_at_work_until_none_is() {
    let pair = Pair::new();
    let folder = pair.there.0.join("Comet");
    std::fs::create_dir_all(&folder).unwrap();
    let (here, there) = (talk(&pair.here, "Orbit", "First look"), play_in(&pair.there, &folder, TEAM));
    let mut app = main_window(&pair.here, &here);
    let row = format!("agent studio.{there}");
    until(|| say(&mut app, "row-team") == [format!("studio.{there} 2")]);
    until(|| tip(&mut app, &row).contains("2 sub-agents at work"));
    pair.there.ok(&["chat", "answer", &there, "i3", "allow"]);
    until(|| say(&mut app, "row-team") == [format!("studio.{there} 1")]);
    app.click(&row);
    see(&mut app, &format!("\npane {there} "));
    app.still();
    assert_eq!(say(&mut app, "row-team"), [format!("studio.{there} 1")]);
    pair.there.ok(&["chat", "answer", &there, "i4", "allow"]);
    until(|| say(&mut app, "row-team").is_empty());
}

/// A press on the number shows who they are under the row, each with what it
/// does now, and nothing else moves; they stay there while something else is in
/// front, and each leads to its step in the chat.
#[test]
fn a_press_on_the_number_shows_who_is_at_work_and_each_leads_to_its_step() {
    let pair = Pair::new();
    let folder = pair.there.0.join("Comet");
    std::fs::create_dir_all(&folder).unwrap();
    let (here, there) = (talk(&pair.here, "Orbit", "First look"), play_in(&pair.there, &folder, TEAM));
    let mut app = main_window(&pair.here, &here);
    let row = format!("studio.{there}");
    until(|| say(&mut app, "row-team") == [format!("{row} 2")]);
    assert_eq!(say(&mut app, "row-member"), Vec::<String>::new());
    app.click(&format!("row-team {row}"));
    let both = [format!("{row} Read the renderer | Reading src/render.rs"), format!("{row} Read the parser | ")];
    until(|| say(&mut app, "row-member") == both);
    assert_eq!(say(&mut app, "row-team"), [format!("{row} 2 open")]);
    app.still();
    assert!(app.scene().contains(&format!("\npane {here} ")), "{}", app.scene());
    maybe_save_frame(&mut app, pair.here.0.as_path(), "row-team");
    // The menu of the row says it too, and folds them.
    let menu = app.menu_of(&format!("agent {row}"));
    assert!(menu.contains(&"Hide Sub-agents".to_owned()), "{menu:?}");
    app.choose("Hide Sub-agents");
    until(|| say(&mut app, "row-member").is_empty());
    app.menu_of(&format!("agent {row}"));
    app.choose("Show Sub-agents");
    until(|| say(&mut app, "row-member") == both);
    // The first of them leads to its step, where the chat is.
    app.click(&format!("row-member {row}"));
    see(&mut app, "\ntalk-landed a1 ");
    assert!(app.scene().contains(&format!("\npane {there} ")), "{}", app.scene());
    // Once one is done the other is left, and none once both are.
    pair.there.ok(&["chat", "answer", &there, "i3", "allow"]);
    until(|| say(&mut app, "row-member") == [both[1].clone()]);
    pair.there.ok(&["chat", "answer", &there, "i4", "allow"]);
    until(|| say(&mut app, "row-member").is_empty() && say(&mut app, "row-team").is_empty());
}
