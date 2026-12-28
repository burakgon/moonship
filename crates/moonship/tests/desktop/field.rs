//! The field of a chat as one writes in it: lists and blocks of code go on
//! as Markdown has them, in the field of new work too, and the key that
//! sends knows whether it stands in one of them.
use super::send_key::set;
use super::starting::{new_card, orbit, words};
use super::talking::{COMMAND, SHIFT, answer_of, approval, composer, open, play, press, takes_a_yes};
use super::*;

const RETURN: u16 = 0x24;
const TAB: u16 = 0x30;
const TICK: u16 = 0x32;
/// ⌘ as a person holds it on this system: Ctrl on Linux.
const HELD: usize = if cfg!(target_os = "linux") { 1 << 18 } else { COMMAND };

/// A conversation at rest whose agent asks before it edits, and can be told
/// to go on without asking.
const RESTS: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat","options":[{"id":"mode","name":"Mode","value":"default","shown":"Ask before edits","choices":[{"id":"default","name":"Ask before edits","access":"ask"},{"id":"acceptEdits","name":"Edit automatically","access":"edits"}]}]}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go on with the bench","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-80000,"ms":72000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"Done."}]}
"#;

fn enter(app: &mut App, held: usize) {
    press(app, RETURN, held, ["\r"; 3]);
}

fn tab(app: &mut App, out: bool) {
    press(app, TAB, if out { SHIFT } else { 0 }, ["\t", "\t", "\u{19}"]);
}

fn ticks(app: &mut App) {
    for _ in 0..3 {
        press(app, TICK, 0, ["`", "`", "~"]);
    }
}

fn said(host: &Client, id: &str, words: &str) -> bool {
    host.ok(&["chat", "read", id, "--json"]).contains(&format!(r#""text":"{words}""#))
}

/// What the agent may do, as the chip under the field says it.
fn access(app: &mut App) -> String {
    app.scene().lines().find(|line| line.starts_with("talk-dock access ")).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).unwrap_or_default()
}

/// Tab in an item sets it in under the one above it and the numbers go by
/// that; Shift+Tab takes it out again, and pressed once too often there
/// changes nothing of what the agent may do, as it does behind other words.
#[test]
fn tab_sets_an_item_in_and_shift_tab_out_and_elsewhere_goes_to_the_next_permission() {
    let host = Client::new();
    play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    until(|| access(&mut app).starts_with("Ask Before Edits"));
    let asks = access(&mut app);
    app.ask("commit 1. Look at the bench");
    enter(&mut app, SHIFT);
    app.ask("commit Mend it");
    until(|| composer(&mut app) == "1. Look at the bench⏎2. Mend it");
    tab(&mut app, false);
    until(|| composer(&mut app) == "1. Look at the bench⏎   1. Mend it");
    tab(&mut app, true);
    until(|| composer(&mut app) == "1. Look at the bench⏎2. Mend it");
    tab(&mut app, true);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!((composer(&mut app).as_str(), access(&mut app)), ("1. Look at the bench⏎2. Mend it", asks));
    // The empty item leaves the list, and there it is the permission's again.
    enter(&mut app, SHIFT);
    enter(&mut app, SHIFT);
    app.ask("commit That is all");
    until(|| composer(&mut app) == "1. Look at the bench⏎2. Mend it⏎That is all");
    tab(&mut app, true);
    until(|| access(&mut app).starts_with("Accept Edits"));
    assert_eq!(composer(&mut app), "1. Look at the bench⏎2. Mend it⏎That is all");
}

/// Return behind three ticks makes a block of code and writes on in it;
/// ⌘Return sends it all from there, and behind the row that closes the block
/// Return is a line under it, and sends after that as anywhere.
#[test]
fn return_makes_a_block_of_code_and_a_line_in_it_and_command_return_sends() {
    let host = Client::new();
    let id = play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    ticks(&mut app);
    enter(&mut app, 0);
    until(|| composer(&mut app) == "```⏎⏎```");
    app.ask("commit cargo bench");
    enter(&mut app, 0);
    app.ask("commit cargo test");
    until(|| composer(&mut app) == "```⏎cargo bench⏎cargo test⏎```");
    assert!(!said(&host, &id, "```"), "sent from within the block");
    enter(&mut app, HELD);
    until(|| said(&host, &id, "```\\ncargo bench\\ncargo test\\n```"));
    until(|| composer(&mut app).is_empty());
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit cargo bench");
    enter(&mut app, 0);
    ticks(&mut app);
    until(|| composer(&mut app) == "```⏎cargo bench⏎```");
    enter(&mut app, 0);
    app.ask("commit is slow");
    until(|| composer(&mut app) == "```⏎cargo bench⏎```⏎is slow");
    enter(&mut app, 0);
    until(|| said(&host, &id, "```\\ncargo bench\\n```\\nis slow"));
}

/// A long text pasted into a block of code stays in it, where it is a file
/// anywhere else.
#[test]
fn a_long_paste_in_a_block_of_code_stays_in_it() {
    let host = Client::new();
    play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let long = vec!["let frame = 1;"; 60].join("\\n");
    ticks(&mut app);
    enter(&mut app, 0);
    until(|| composer(&mut app) == "```⏎⏎```");
    app.ask(&format!("paste-lines {long}"));
    until(|| composer(&mut app) == format!("```⏎{}⏎```", vec!["let frame = 1;"; 60].join("⏎")));
    assert!(!app.scene().contains("| files "), "{}", app.scene());
    // Under the block, where the arrow made a line.
    for _ in 0..2 {
        press(&mut app, 0x7d, 0, [""; 3]);
    }
    until(|| composer(&mut app).ends_with("⏎```⏎"));
    app.ask(&format!("paste-lines {long}"));
    see(&mut app, "| files Pasted text");
}

/// Over an approval ⌘Return allows, with words in the field too: from a
/// block of code, where it is what sends, it sends them with the no.
#[test]
fn from_a_block_of_code_command_return_never_allows() {
    let host = Client::new();
    set(&host, "send-with = return\n");
    let id = play(&host, &approval(0));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    takes_a_yes(&mut app, "i3");
    app.ask("commit Run only this:");
    enter(&mut app, SHIFT);
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit cargo bench idle");
    until(|| composer(&mut app) == "Run only this:⏎```⏎cargo bench idle⏎```");
    assert_eq!(answer_of(&host, &id, "i3"), None);
    enter(&mut app, HELD);
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!(answer.contains(r#""choice":"deny""#) && answer.contains("cargo bench idle"), "{answer}");
}

/// The words of new work are written by the same rules, and Return in a block
/// of code there begins none.
#[test]
fn new_work_is_written_with_lists_and_code_too() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    app.ask("commit - Look at the bench");
    enter(&mut app, SHIFT);
    app.ask("commit Mend it");
    tab(&mut app, false);
    until(|| words(&mut app) == "- Look at the bench⏎  - Mend it");
    enter(&mut app, SHIFT);
    enter(&mut app, SHIFT);
    enter(&mut app, SHIFT);
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit cargo bench");
    enter(&mut app, 0);
    until(|| words(&mut app) == "- Look at the bench⏎  - Mend it⏎```⏎cargo bench⏎⏎```");
    assert!(app.scene().contains("new-words field "), "{}", app.scene());
}
