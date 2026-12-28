//! What the row of a chat says of it: that words wait in its field, and how
//! many of its sub-agents are at work.
use super::onward::talk;
use super::own_window::main_window;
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

/// Two sub-agents at work and a question before one of them ends; the other
/// ends with the turn.
const TEAM: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Look through both","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0},{"id":"a1","kind":"step","turn":"i2","verb":"agent","title":"Asking a sub-agent","what":"Read the renderer","state":"doing"},{"id":"a2","kind":"step","turn":"i2","verb":"agent","title":"Asking a sub-agent","what":"Read the parser","state":"doing"}]}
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
