//! The window by keyboard: the keys that go round its parts, each of which is
//! as the keyboard left it, and what the arrows, Tab and Return do in the list
//! and in a chat.
use super::talking::{DONE, SHIFT, composer, open, play, press};
use super::*;

const RETURN: u16 = 0x24;
const TAB: u16 = 0x30;
const ESCAPE: u16 = 0x35;
const F6: u16 = 0x61;
const HOME: u16 = 0x73;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;

/// What has the keyboard in the list, or in a chat but in its field, as the
/// window tells it; nothing where that is a field, a Terminal or the panel.
fn keyed(app: &mut App) -> String {
    app.scene().lines().find(|line| line.starts_with("list-keys ") || line.starts_with("talk-keys ")).unwrap_or_default().to_owned()
}

/// Presses a key that types nothing, and tells what has the keyboard then.
fn goes(app: &mut App, code: u16, held: usize) -> String {
    press(app, code, held, [""; 3]);
    keyed(app)
}

/// Goes round with the commands of the Go menu.
fn round(app: &mut App, back: bool) -> String {
    app.ask(if back { "command 352" } else { "command 351" });
    keyed(app)
}

#[test]
fn a_key_goes_round_the_parts_of_the_window_and_each_is_as_it_was_left() {
    let host = Client::new();
    let shell = terminal_in(&host, "Notes", "Shell");
    let id = play(&host, DONE);
    std::fs::write(host.0.join("Orbit/notes.md"), "one\n").unwrap();
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    see(&mut app, "\nprojects-ready\n");
    app.show_files("file notes.md");
    let caret = format!("\ntalk-caret {id} ");
    see(&mut app, &caret);
    // Back from the field is what was said, first at what stands nearest to
    // the field.
    let foot = round(&mut app, true);
    assert!(foot.starts_with("talk-keys i5 ") && !app.scene().contains(&caret), "{foot}");
    let link = goes(&mut app, UP, 0);
    assert!(link.starts_with("talk-keys i5 ") && link.ends_with(" the notes"), "{link}");
    // Then the list, first at the row of what is in front.
    let front = round(&mut app, true);
    assert!(front.starts_with("list-keys "), "{front}");
    let top = goes(&mut app, HOME, 0);
    assert!(top.starts_with("list-keys ") && top != front, "{top}");
    // On round from there: what was said, the field, the files and the list,
    // each where it was.
    assert_eq!(round(&mut app, false), link);
    assert_eq!(round(&mut app, false), "");
    assert!(app.scene().contains(&caret), "{}", app.scene());
    assert_eq!(round(&mut app, false), "");
    see(&mut app, "\nfiles tree-keys ");
    until(|| !app.scene().contains(&caret));
    assert_eq!(round(&mut app, false), top);
    assert!(!app.scene().contains("\nfiles tree-keys "), "{}", app.scene());
    // F6 does it by itself.
    assert_eq!(goes(&mut app, F6, 0), link);
    assert_eq!(goes(&mut app, F6, SHIFT), top);
    // What lies over the window keeps the keyboard until it goes.
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch everything ");
    assert_eq!((round(&mut app, true), goes(&mut app, F6, 0)), (String::new(), String::new()));
    see(&mut app, "\nsearch everything ");
    press(&mut app, ESCAPE, 0, ["\u{1b}"; 3]);
    // The command took it out of the list: the field has it again.
    see(&mut app, &caret);
    round(&mut app, true);
    assert_eq!(round(&mut app, true), top);

    // Return goes where a press on the row does, and the keyboard with it.
    until(|| {
        let there = keyed(&mut app).contains("Notes\"");
        if !there {
            goes(&mut app, DOWN, 0);
        }
        there
    });
    press(&mut app, RETURN, 0, ["\r"; 3]);
    see(&mut app, &format!("\npane {shell} "));
    assert_eq!(keyed(&mut app), "");
    type_keys(&mut app, "hello");
    until_written(&host, &shell, "hello");
    // In a Terminal F6 is its program's; the menu's keys go round there, too.
    assert_eq!(goes(&mut app, F6, 0), "");
    until_written(&host, &shell, "hello^[[17~");
    assert!(round(&mut app, true).contains("Notes\""), "{}", app.scene());
    // Esc leads out of the list, and so does what is written.
    assert_eq!(goes(&mut app, ESCAPE, 0), "");
    round(&mut app, true);
    type_keys(&mut app, "again");
    until_written(&host, &shell, "hello^[[17~again");
    assert_eq!(keyed(&mut app), "");
}

/// From the field up, line by line: what is folded opens as with a press, and
/// what is written goes to the field.
#[test]
fn what_was_said_in_a_chat_is_gone_through_and_opened_by_keyboard() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-fold i2 ");
    let caret = format!("\ntalk-caret {id} ");
    see(&mut app, &caret);
    round(&mut app, true);
    goes(&mut app, UP, 0);
    let turn = goes(&mut app, UP, 0);
    assert!(turn.starts_with("talk-keys i2 "), "{turn}");
    press(&mut app, RETURN, 0, ["\r"; 3]);
    see(&mut app, "\ntalk-fold-open i2 ");
    assert!(goes(&mut app, DOWN, 0).starts_with("talk-keys i3 "), "{}", app.scene());
    assert!(goes(&mut app, DOWN, 0).starts_with("talk-keys i4 "), "{}", app.scene());
    press(&mut app, RETURN, 0, ["\r"; 3]);
    see(&mut app, "\ntalk-box i4 ");
    type_keys(&mut app, "And now");
    until(|| composer(&mut app) == "And now");
    assert!(app.scene().contains(&caret) && keyed(&mut app).is_empty(), "{}", app.scene());

    // Tab goes on from what was written, over the buttons under it to those
    // at the top; the menu of one there opens at it.
    until(|| goes(&mut app, TAB, 0).ends_with("Hit(Read(More))"));
    // Down alone: a window under test puts a menu away with any key.
    app.ask(&format!("key down {RETURN:x} 0 0d 0d 0d"));
    see(&mut app, "\nmenu-row ");
    let scene = app.scene();
    let from: Vec<i32> = scene.lines().find_map(|line| line.strip_prefix("menu-from ")).unwrap_or_default().split(' ').map_while(|n| n.parse().ok()).collect();
    let more = rect_of(&scene, &format!("talk-more {id} "));
    assert!(from.len() == 4 && from.iter().zip(more).all(|(a, b)| (a - b).abs() <= 3), "{from:?} is not {more:?}");
    press(&mut app, ESCAPE, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\nmenu-row "));
    // The key went on to the chat, too, which only a window under test lets
    // it: the field has the keyboard again.
    see(&mut app, &caret);
    assert_eq!(composer(&mut app), "And now");
}
