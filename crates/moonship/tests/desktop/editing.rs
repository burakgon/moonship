//! The keys every text on this system answers: a file, a task and a field
//! edit alike. A Terminal and the menus keep theirs.
use super::*;
use std::time::{Duration, Instant};

const SHIFT: usize = 1 << 17;
const CONTROL: usize = 1 << 18;
#[cfg(target_os = "macos")]
const OPTION: usize = 1 << 19;
const COMMAND: usize = 1 << 20;

/// A key: its code, and what it types, or the character a Mac gives a key
/// that types nothing.
type Press = (u16, &'static str);
const LEFT: Press = (0x7b, "\u{f702}");
const RIGHT: Press = (0x7c, "\u{f703}");
const DOWN: Press = (0x7d, "\u{f701}");
const UP: Press = (0x7e, "\u{f700}");
const HOME: Press = (0x73, "\u{f729}");
const END: Press = (0x77, "\u{f72b}");
const BACKSPACE: Press = (0x33, "\u{7f}");
const DELETE: Press = (0x75, "\u{f728}");
const RETURN: Press = (0x24, "\r");

/// Presses a key as a keyboard does, with Control typing the letter's
/// control character.
fn press(app: &mut App, held: usize, (code, types): Press) {
    let hex = |s: &str| s.bytes().map(|b| format!("{b:02x}")).collect::<String>();
    let letter = types.starts_with(|c: char| c.is_ascii_alphabetic());
    let typed = if held & CONTROL != 0 && letter { char::from(types.as_bytes()[0] & 0x1f).to_string() } else { types.to_string() };
    let function = match types.chars().next() {
        Some('\u{f700}'..='\u{f703}') => 1 << 21 | 1 << 23,
        Some('\u{f704}'..='\u{f8ff}') => 1 << 23,
        _ => 0,
    };
    app.ask(&format!("key down {code:x} {:x} {} {} {}", held | function, hex(&typed), hex(types), hex(&types.to_uppercase())));
}

/// What Copy gives.
fn copied(app: &mut App) -> String {
    let said = app.ask("copy").replace("\\n", "\n");
    said.strip_prefix("ok ").unwrap_or("").trim_end_matches('\n').to_string()
}

/// What a field of a card says, with the cursor as | or what is selected in
/// [], from the card's line in the scene.
fn said_in(scene: &str, card: &str) -> String {
    let line = scene.lines().find(|line| line.starts_with(card)).unwrap();
    let (place, text) = line.split_once(" text ").unwrap();
    let mut text = text.to_string();
    if let Some((_, span)) = place.split_once(" selected@") {
        let (start, end) = span.split_once('-').unwrap();
        text.insert(end.parse().unwrap(), ']');
        text.insert(start.parse().unwrap(), '[');
    } else if let Some((_, at)) = place.split_once(" caret@") {
        text.insert(at.parse().unwrap(), '|');
    } else if let Some(all) = text.strip_suffix(" selected") {
        text = format!("[{all}]");
    } else {
        text.push('|');
    }
    text
}

/// Writes `lines`, then puts the cursor `at` characters into the last but
/// one of them, or into the only one, with the plainest keys there are.
fn write(app: &mut App, lines: &[&str], at: usize) {
    app.ask("select-all");
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            press(app, SHIFT, RETURN);
        }
        app.ask(&format!("commit {line}"));
    }
    if lines.len() > 1 {
        press(app, 0, UP);
    }
    press(app, 0, HOME);
    for _ in 0..at {
        press(app, 0, RIGHT);
    }
}

/// Presses each key in `lines` with the cursor at `at`, and compares what it
/// leaves: the cursor as |, what is selected in [], and a line's end as /.
#[track_caller]
fn check(app: &mut App, place: &str, lines: &[&str], at: usize, keys: &[(&str, usize, Press, &str)]) {
    let mut wrong = Vec::new();
    for &(name, held, key, want) in keys {
        write(app, lines, at);
        press(app, held, key);
        let mut left = want.replace('/', "\n");
        let selected = left.split_once('[').and_then(|(_, rest)| rest.split_once(']')).map(|(selected, _)| selected.to_string());
        if let Some(selected) = selected {
            let got = copied(app);
            if got != selected {
                wrong.push(format!("{name} selects {got:?}, not {selected:?}"));
                continue;
            }
            left = left.replace(&format!("[{selected}]"), "|");
        }
        app.ask("commit |");
        app.ask("select-all");
        let got = copied(app);
        if got != left {
            wrong.push(format!("{name} leaves {got:?}, not {left:?}"));
        }
    }
    assert!(wrong.is_empty(), "{place}: {} of {} keys are wrong\n{}", wrong.len(), keys.len(), wrong.join("\n"));
}

const TEXT: [&str; 3] = ["alpha beta gamma", "delta epsilon zeta", "eta theta iota"];
const AT: usize = "delta epsi".len();

/// In text of several lines, from "epsi|lon".
#[cfg(target_os = "macos")]
const KEYS: &[(&str, usize, Press, &str)] = &[
    ("⌥→", OPTION, RIGHT, "alpha beta gamma/delta epsilon| zeta/eta theta iota"),
    ("⌥←", OPTION, LEFT, "alpha beta gamma/delta |epsilon zeta/eta theta iota"),
    ("⌘→", COMMAND, RIGHT, "alpha beta gamma/delta epsilon zeta|/eta theta iota"),
    ("⌘←", COMMAND, LEFT, "alpha beta gamma/|delta epsilon zeta/eta theta iota"),
    ("⌘↑", COMMAND, UP, "|alpha beta gamma/delta epsilon zeta/eta theta iota"),
    ("⌘↓", COMMAND, DOWN, "alpha beta gamma/delta epsilon zeta/eta theta iota|"),
    ("⇧⌥→", SHIFT | OPTION, RIGHT, "alpha beta gamma/delta epsi[lon] zeta/eta theta iota"),
    ("⇧⌥←", SHIFT | OPTION, LEFT, "alpha beta gamma/delta [epsi]lon zeta/eta theta iota"),
    ("⇧⌘→", SHIFT | COMMAND, RIGHT, "alpha beta gamma/delta epsi[lon zeta]/eta theta iota"),
    ("⇧⌘←", SHIFT | COMMAND, LEFT, "alpha beta gamma/[delta epsi]lon zeta/eta theta iota"),
    ("⇧⌘↑", SHIFT | COMMAND, UP, "[alpha beta gamma/delta epsi]lon zeta/eta theta iota"),
    ("⇧⌘↓", SHIFT | COMMAND, DOWN, "alpha beta gamma/delta epsi[lon zeta/eta theta iota]"),
    ("⌥⌫", OPTION, BACKSPACE, "alpha beta gamma/delta |lon zeta/eta theta iota"),
    ("⌥⌦", OPTION, DELETE, "alpha beta gamma/delta epsi| zeta/eta theta iota"),
    ("⌘⌫", COMMAND, BACKSPACE, "alpha beta gamma/|lon zeta/eta theta iota"),
    ("⌘⌦", COMMAND, DELETE, "alpha beta gamma/delta epsi|/eta theta iota"),
    ("⌃A", CONTROL, (0x00, "a"), "alpha beta gamma/|delta epsilon zeta/eta theta iota"),
    ("⌃E", CONTROL, (0x0e, "e"), "alpha beta gamma/delta epsilon zeta|/eta theta iota"),
    ("⌃F", CONTROL, (0x03, "f"), "alpha beta gamma/delta epsil|on zeta/eta theta iota"),
    ("⌃B", CONTROL, (0x0b, "b"), "alpha beta gamma/delta eps|ilon zeta/eta theta iota"),
    ("⌃⇧E", CONTROL | SHIFT, (0x0e, "e"), "alpha beta gamma/delta epsi[lon zeta]/eta theta iota"),
    ("⌃H", CONTROL, (0x04, "h"), "alpha beta gamma/delta eps|lon zeta/eta theta iota"),
    ("⌃D", CONTROL, (0x02, "d"), "alpha beta gamma/delta epsi|on zeta/eta theta iota"),
    ("⌃K", CONTROL, (0x28, "k"), "alpha beta gamma/delta epsi|/eta theta iota"),
];
#[cfg(target_os = "linux")]
const KEYS: &[(&str, usize, Press, &str)] = &[
    ("Ctrl+Right", CONTROL, RIGHT, "alpha beta gamma/delta epsilon| zeta/eta theta iota"),
    ("Ctrl+Left", CONTROL, LEFT, "alpha beta gamma/delta |epsilon zeta/eta theta iota"),
    ("Ctrl+Shift+Right", CONTROL | SHIFT, RIGHT, "alpha beta gamma/delta epsi[lon] zeta/eta theta iota"),
    ("Ctrl+Shift+Left", CONTROL | SHIFT, LEFT, "alpha beta gamma/delta [epsi]lon zeta/eta theta iota"),
    ("Ctrl+Home", CONTROL, HOME, "|alpha beta gamma/delta epsilon zeta/eta theta iota"),
    ("Ctrl+End", CONTROL, END, "alpha beta gamma/delta epsilon zeta/eta theta iota|"),
    ("Ctrl+Shift+Home", CONTROL | SHIFT, HOME, "[alpha beta gamma/delta epsi]lon zeta/eta theta iota"),
    ("Ctrl+Shift+End", CONTROL | SHIFT, END, "alpha beta gamma/delta epsi[lon zeta/eta theta iota]"),
    ("Ctrl+Backspace", CONTROL, BACKSPACE, "alpha beta gamma/delta |lon zeta/eta theta iota"),
    ("Ctrl+Delete", CONTROL, DELETE, "alpha beta gamma/delta epsi| zeta/eta theta iota"),
];

/// On both systems, in text of several lines.
const EVERYWHERE: &[(&str, usize, Press, &str)] = &[
    ("Home", 0, HOME, "alpha beta gamma/|delta epsilon zeta/eta theta iota"),
    ("End", 0, END, "alpha beta gamma/delta epsilon zeta|/eta theta iota"),
    ("Shift+Home", SHIFT, HOME, "alpha beta gamma/[delta epsi]lon zeta/eta theta iota"),
    ("Shift+End", SHIFT, END, "alpha beta gamma/delta epsi[lon zeta]/eta theta iota"),
    ("Shift+Right", SHIFT, RIGHT, "alpha beta gamma/delta epsi[l]on zeta/eta theta iota"),
];

/// In a field, from "be|ta".
#[cfg(target_os = "macos")]
const FIELD: &[(&str, usize, Press, &str)] = &[
    ("⌥→", OPTION, RIGHT, "alpha beta| gamma"),
    ("⇧⌥←", SHIFT | OPTION, LEFT, "alpha [be]ta gamma"),
    ("⇧⌘→", SHIFT | COMMAND, RIGHT, "alpha be[ta gamma]"),
    ("⇧⌘←", SHIFT | COMMAND, LEFT, "[alpha be]ta gamma"),
    ("⌃A", CONTROL, (0x00, "a"), "|alpha beta gamma"),
    ("⌃E", CONTROL, (0x0e, "e"), "alpha beta gamma|"),
    ("⌃B", CONTROL, (0x0b, "b"), "alpha b|eta gamma"),
    ("⌃H", CONTROL, (0x04, "h"), "alpha b|ta gamma"),
    ("⌃K", CONTROL, (0x28, "k"), "alpha be|"),
    ("⌃U", CONTROL, (0x20, "u"), "|ta gamma"),
    ("⌃W", CONTROL, (0x0d, "w"), "alpha |ta gamma"),
];
#[cfg(target_os = "linux")]
const FIELD: &[(&str, usize, Press, &str)] = &[
    ("Ctrl+Right", CONTROL, RIGHT, "alpha beta| gamma"),
    ("Ctrl+Shift+Right", CONTROL | SHIFT, RIGHT, "alpha be[ta] gamma"),
    ("Ctrl+Shift+Left", CONTROL | SHIFT, LEFT, "alpha [be]ta gamma"),
    ("Ctrl+Shift+Home", CONTROL | SHIFT, HOME, "[alpha be]ta gamma"),
    ("Ctrl+Shift+End", CONTROL | SHIFT, END, "alpha be[ta gamma]"),
    ("Ctrl+Backspace", CONTROL, BACKSPACE, "alpha |ta gamma"),
    ("Ctrl+K", CONTROL, (0x28, "k"), "alpha be|"),
    ("Ctrl+U", CONTROL, (0x20, "u"), "|ta gamma"),
];

fn start(host: &Client) -> App {
    start_with(host, "Original")
}

/// A window with a file that says `text` open in front of its Terminal,
/// another to commit, and an agent.
fn start_with(host: &Client, text: &str) -> App {
    use std::os::unix::fs::PermissionsExt;
    github_fixture(host);
    let orbit = host.0.join("Orbit");
    std::fs::write(orbit.join("notes.txt"), text).unwrap();
    for args in [&["add", "-A"][..], &["-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-qm", "Start"]] {
        let done = Command::new("git").args(args).current_dir(&orbit).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(done.status.success(), "{done:?}");
    }
    std::fs::write(orbit.join("plan.txt"), "Second").unwrap();
    let bin = host.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("codex"), "#!/bin/sh\nexec cat\n").unwrap();
    crate::stand_ins::ready_to_run(&bin.join("codex"));
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    until(|| app.scene().contains("files-lines "));
    app
}

/// Opens the card for a new workspace over the file, where a task is
/// written in as many lines as it takes.
fn write_a_task(app: &mut App) {
    app.ask("command 81");
    see(app, "new-words field ");
}

#[test]
fn a_file_answers_the_keys_text_has_everywhere() {
    let host = Client::new();
    let mut app = start(&host);
    check(&mut app, "in a file", &TEXT, AT, EVERYWHERE);
    check(&mut app, "in a file", &TEXT, AT, KEYS);
}

#[test]
fn a_task_answers_the_keys_text_has_everywhere() {
    let host = Client::new();
    let mut app = start(&host);
    write_a_task(&mut app);
    check(&mut app, "in a task", &TEXT, AT, EVERYWHERE);
    check(&mut app, "in a task", &TEXT, AT, KEYS);
}

#[test]
fn a_field_answers_the_keys_text_has_everywhere() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("command 8");
    check(&mut app, "finding in a file", &["alpha beta gamma"], "alpha be".len(), FIELD);
}

/// A window with nothing in front of its Terminal.
fn start_bare(host: &Client) -> App {
    let mut app = start(host);
    app.ask("command 7");
    until(|| !app.scene().contains("files-lines "));
    app
}

const LINE_OF_TEXT: [&str; 1] = ["alpha beta gamma"];

#[test]
fn a_terminals_new_name_answers_the_keys_text_has_everywhere() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 44");
    until(|| app.scene().contains("rename card "));
    check(&mut app, "renaming", &LINE_OF_TEXT, "alpha be".len(), FIELD);
}

#[test]
fn a_setting_answers_the_keys_text_has_everywhere() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 1");
    app.ask("settings terminal");
    until(|| app.scene().contains("setting command "));
    app.click("setting command");
    until(|| app.scene().contains("field command "));
    check(&mut app, "a setting", &LINE_OF_TEXT, "alpha be".len(), FIELD);
}

#[test]
fn finding_in_a_terminal_answers_the_keys_text_has_everywhere() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 8");
    until(|| app.scene().contains("find bar "));
    check(&mut app, "finding in a terminal", &LINE_OF_TEXT, "alpha be".len(), FIELD);
}

#[test]
fn search_answers_the_keys_text_has_everywhere() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 25");
    see(&mut app, "picker card ");
    check(&mut app, "Search", &LINE_OF_TEXT, "alpha be".len(), FIELD);
}

/// A letter of two keys, as é where ´ is a dead key, is typed in a file, a
/// task and a field like any other, and shows while it is made.
#[test]
fn a_letter_made_of_two_keys_shows_while_it_is_made_and_is_typed_in_every_text() {
    let host = Client::new();
    let mut app = start(&host);
    let write = |app: &mut App| {
        app.ask("select-all");
        type_keys(app, "Caf");
        type_made(app, &host);
        type_keys(app, " noir");
        app.ask("select-all");
        assert_eq!(copied(app), "Café noir", "{}", app.scene());
    };
    // A file, and what is looked for in it.
    write(&mut app);
    app.ask("command 8");
    write(&mut app);
    send_key(&mut app, 0x35, 0);
    write_a_task(&mut app);
    write(&mut app);
    app.ask("command 25");
    see(&mut app, "picker card ");
    write(&mut app);
}

/// Selects to the start of a line of text, with a key that only text has:
/// AppKit keeps the Mac's, and on Linux it scrolls to the top.
const TO_START: (usize, Press) = if cfg!(target_os = "macos") { (SHIFT | COMMAND, LEFT) } else { (CONTROL | SHIFT, HOME) };
const ESCAPE: Press = (0x35, "\u{1b}");

/// What the window shows, a line for each thing.
fn shown(app: &mut App) -> Vec<String> {
    app.scene().lines().map(str::to_owned).collect()
}

#[test]
fn the_text_of_every_tool_answers_them_and_the_file_behind_does_not() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("resize 1400 860");
    app.ask("select-all");
    app.ask("commit Kept");
    // Each: the command that opens it, then what is clicked in it.
    for (tool, command, clicked) in [
        ("the tree", 0, "explorer find"),
        ("a new workspace", 81, ""),
        ("a new computer", 62, "computers-add"),
        ("Search", 25, ""),
        ("a review", 8, "change search"),
    ] {
        if tool == "a review" {
            app.ask("review-changes");
            see(&mut app, "change-line 2 ");
        }
        if command != 0 {
            app.ask(&format!("command {command}"));
        }
        if !clicked.is_empty() {
            until(|| app.scene().lines().any(|l| l.starts_with(&format!("{clicked} "))));
            app.click(clicked);
        }
        // Until what it read has arrived.
        let mut empty = Vec::new();
        until(|| {
            std::thread::sleep(Duration::from_millis(300));
            let before = std::mem::replace(&mut empty, shown(&mut app));
            before == empty
        });
        app.ask("commit alpha beta");
        until(|| shown(&mut app) != empty);
        press(&mut app, TO_START.0, TO_START.1);
        press(&mut app, 0, BACKSPACE);
        let deadline = patience();
        while shown(&mut app) != empty {
            assert!(Instant::now() < deadline, "{tool} keeps some of its text: {}", app.scene());
            std::thread::sleep(Duration::from_millis(20));
        }
        until(|| {
            press(&mut app, 0, ESCAPE);
            let scene = app.scene();
            scene.contains("files-lines ") && !scene.contains("explorer done ") && !scene.contains("picker ")
        });
    }
    app.ask("select-all");
    assert_eq!(copied(&mut app), "Kept");
}

#[test]
fn a_terminal_keeps_its_keys_beside_a_file() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("resize 1460 840");
    app.ask("select-all");
    app.ask("commit Kept");
    app.dock_file(true);
    app.click("pane 1");
    // The Terminal's driver writes a control character as ^ and its letter.
    for (code, letter) in [(0x00, "a"), (0x2d, "n"), (0x0e, "e")] {
        press(&mut app, CONTROL, (code, letter));
    }
    // None of these types anything in a Terminal.
    press(&mut app, TO_START.0, TO_START.1);
    if cfg!(target_os = "macos") {
        press(&mut app, COMMAND, UP);
        press(&mut app, SHIFT | COMMAND, DOWN);
    }
    app.ask("commit x");
    until(|| host.ok(&["read", "1"]).contains('x'));
    assert_eq!(host.ok(&["read", "1"]).trim(), "^A^N^Ex");
    app.click("file-tab notes.txt");
    app.ask("select-all");
    assert_eq!(copied(&mut app), "Kept");
    // Between Panes, Ctrl+Shift and an arrow still goes from one to another.
    #[cfg(target_os = "linux")]
    {
        app.click("pane 1");
        app.ask("command 19");
        until(|| app.scene().contains("pane 2 "));
        press(&mut app, CONTROL | SHIFT, LEFT);
        app.ask("commit y");
        until(|| host.ok(&["read", "1"]).contains("^A^N^Exy"));
    }
}

/// Command on a Mac, Control on Linux.
const PRIMARY: usize = if cfg!(target_os = "macos") { COMMAND } else { CONTROL };
const UNDO: Press = (0x06, "z");

/// What a text says, with the cursor as |. Two of them at once are no
/// letter typed, which an Undo would take back with those before it.
fn said(app: &mut App) -> String {
    app.ask("commit ||");
    app.ask("select-all");
    let text = copied(app).replace("||", "|");
    press(app, PRIMARY, UNDO);
    text
}

fn a_word_is_one_undo(app: &mut App) {
    app.ask("select-all");
    app.ask("commit alpha");
    type_keys(app, " beta gamma");
    assert_eq!(said(app), "alpha beta gamma|");
    press(app, PRIMARY, UNDO);
    assert_eq!(said(app), "alpha beta|");
    press(app, PRIMARY, UNDO);
    assert_eq!(said(app), "alpha|");
    press(app, PRIMARY, UNDO);
    type_keys(app, "one two");
    press(app, PRIMARY, UNDO);
    press(app, PRIMARY | SHIFT, UNDO);
    for _ in 0..5 {
        press(app, 0, BACKSPACE);
    }
    assert_eq!(said(app), "on|");
    press(app, PRIMARY, UNDO);
    assert_eq!(said(app), "one two|");
    // Going elsewhere and back begins another.
    type_keys(app, "er");
    press(app, 0, LEFT);
    press(app, 0, RIGHT);
    type_keys(app, "s");
    assert_eq!(said(app), "one twoers|");
    press(app, PRIMARY, UNDO);
    assert_eq!(said(app), "one twoer|");
}

#[test]
fn an_undo_takes_back_a_word_or_all_that_delete_took() {
    let host = Client::new();
    let mut app = start(&host);
    a_word_is_one_undo(&mut app);
    write_a_task(&mut app);
    a_word_is_one_undo(&mut app);
}

#[test]
fn an_undo_after_saving_stops_at_what_was_saved() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("select-all");
    type_keys(&mut app, "one");
    press(&mut app, PRIMARY, (0x01, "s"));
    until(|| {
        let scene = app.scene();
        !scene.contains("files-busy") && scene.lines().any(|line| line.starts_with("files-lines ") && line.ends_with(" false"))
    });
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "one");
    type_keys(&mut app, "s");
    assert_eq!(said(&mut app), "ones|");
    press(&mut app, PRIMARY, UNDO);
    assert_eq!(said(&mut app), "one|");
}

#[test]
fn home_in_a_file_goes_to_the_first_word_and_then_before_the_indentation() {
    let host = Client::new();
    let mut app = start_with(&host, "fn main() {\n    let moon = 1;\n}\n");
    press(&mut app, 0, DOWN);
    for want in ["    |let", "|    let", "    |let"] {
        press(&mut app, 0, HOME);
        let text = said(&mut app);
        assert!(text.contains(&format!("{{\n{want} moon = 1;\n}}")), "{text}");
    }
    // ⌃A goes before the indentation at once, as in other editors.
    #[cfg(target_os = "macos")]
    {
        press(&mut app, COMMAND, RIGHT);
        press(&mut app, CONTROL, (0x00, "a"));
        let text = said(&mut app);
        assert!(text.contains("{\n|    let moon = 1;\n}"), "{text}");
    }
}

#[test]
fn deleting_from_the_edge_of_a_line_joins_it_to_the_next() {
    let host = Client::new();
    let mut app = start(&host);
    let (to_start, to_end) = if cfg!(target_os = "macos") {
        ((COMMAND, BACKSPACE), (CONTROL, (0x28, "k")))
    } else {
        ((CONTROL, (0x20, "u")), (CONTROL, (0x28, "k")))
    };
    let joins = |app: &mut App, place| {
        check(app, place, &TEXT, 0, &[("to the start", to_start.0, to_start.1, "alpha beta gamma|delta epsilon zeta/eta theta iota")]);
        check(app, place, &TEXT, "delta epsilon zeta".len(), &[("to the end", to_end.0, to_end.1, "alpha beta gamma/delta epsilon zeta|eta theta iota")]);
    };
    // A file on Linux has no key for it.
    if cfg!(target_os = "macos") {
        joins(&mut app, "in a file");
    }
    write_a_task(&mut app);
    joins(&mut app, "in a task");
}

#[test]
fn a_long_task_is_gone_through_by_the_rows_it_shows() {
    let host = Client::new();
    let mut app = start(&host);
    write_a_task(&mut app);
    let words = "orbit ".repeat(60);
    app.ask("select-all");
    app.ask(&format!("commit {words}end"));
    let edge = if cfg!(target_os = "macos") { (COMMAND, LEFT) } else { (0, HOME) };
    let cursor = |app: &mut App| said(app).find('|').unwrap();
    press(&mut app, edge.0, edge.1);
    let last = cursor(&mut app);
    assert!(last > 0 && last < words.len() && last % 6 == 0, "{last}");
    press(&mut app, edge.0, edge.1);
    assert_eq!(cursor(&mut app), 0);
    // Its end is before the space the next row begins after.
    let end = if cfg!(target_os = "macos") { (COMMAND, RIGHT) } else { (0, END) };
    press(&mut app, end.0, end.1);
    let first = cursor(&mut app);
    assert!(first > 0 && first < last && first % 6 == 5, "{first}");
    press(&mut app, end.0, end.1);
    assert_eq!(cursor(&mut app), words.len() + "end".len());
    // ⌃A and ⌃E go by the line, however many rows it takes.
    #[cfg(target_os = "macos")]
    {
        press(&mut app, CONTROL, (0x00, "a"));
        assert_eq!(cursor(&mut app), 0);
        press(&mut app, CONTROL, (0x0e, "e"));
        assert_eq!(cursor(&mut app), words.len() + "end".len());
    }
}

#[test]
fn three_clicks_select_a_paragraph_of_a_task() {
    let host = Client::new();
    let mut app = start(&host);
    write_a_task(&mut app);
    write(&mut app, &TEXT, 0);
    // On its first line, at two pixels to a point.
    let [x, y, ..] = rect_of(&app.scene(), "new-words field ");
    let (x, y) = (x + 60, y + 40);
    for clicks in 1..=3 {
        app.ask(&format!("mouse down 0 {x} {y} {clicks}"));
        app.ask(&format!("mouse up 0 {x} {y} {clicks}"));
    }
    assert_eq!(copied(&mut app), TEXT[0]);
}

/// Clicks in the field of a card whose line in the scene starts with `card`,
/// `at` pixels right of its left edge and `down` from its top.
fn click_in(app: &mut App, card: &str, (at, down): (i32, i32), clicks: usize) {
    let [x, y, ..] = rect_of(&app.scene(), card);
    for click in 1..=clicks {
        for kind in ["down", "up"] {
            app.ask(&format!("mouse {kind} 0 {} {} {click}", x + at, y + down));
        }
    }
}

/// Double clicks in the words alpha beta gamma, which stand somewhere at the
/// height `y` in what is told as `card`: the word stays as the hand moves a
/// little before it lets go, and the pointer goes on from it by whole words.
#[track_caller]
fn check_a_held_double_click(app: &mut App, card: &str, down: Option<i32>) {
    let [left, top, width, height] = rect_of(&app.scene(), card);
    let y = top + down.unwrap_or(height / 2);
    let taken = |app: &mut App, x: i32, to: i32| {
        let press = |kind: &str, x: i32, clicks: usize| format!("mouse {kind} 0 {x} {y} {clicks}");
        app.at_once(&[press("down", x, 1), press("up", x, 1), press("down", x, 2), press("drag", to, 2), press("up", to, 2)]);
        copied(app)
    };
    let beta: Vec<i32> = (left + 6..left + width.min(420) - 6).step_by(6).filter(|&x| taken(app, x, x) == "beta").collect();
    assert!(beta.len() > 3, "{card}: {beta:?}");
    let (first, middle, last) = (beta[0], beta[beta.len() / 2], beta[beta.len() - 1]);
    for (x, to) in [(middle, middle + 3), (middle, middle - 3), (first, first + 3), (last, last - 3), (first, last), (last, first)] {
        assert_eq!(taken(app, x, to), "beta", "{card}, {x} to {to}");
    }
    assert_eq!(taken(app, first, last + 40), "beta gamma", "{card}");
    assert_eq!(taken(app, last, first - 40), "alpha beta", "{card}");
}

#[test]
fn a_double_click_keeps_its_word_as_the_hand_moves_and_goes_on_by_words_in_every_text() {
    let host = Client::new();
    let mut app = start_with(&host, LINE_OF_TEXT[0]);
    check_a_held_double_click(&mut app, "file-line 1 ", None);
    write_a_task(&mut app);
    app.ask(&format!("commit {}", LINE_OF_TEXT[0]));
    check_a_held_double_click(&mut app, "new-words field ", Some(40));
    // Held on over the Sidebar and the panel, too.
    let [x, y, width, _] = rect_of(&app.scene(), "new-words field ");
    for (from, to) in [(x + width - 4, 40), (x + 2, x + width + 900)] {
        app.at_once(&[format!("mouse down 0 {from} {}", y + 40), format!("mouse drag 0 {to} {}", y + 40), format!("mouse up 0 {to} {}", y + 40)]);
        assert_eq!(copied(&mut app), LINE_OF_TEXT[0], "{from} to {to}");
    }
    press(&mut app, 0, ESCAPE);
    app.ask("command 7");
    until(|| !app.scene().contains("files-lines "));
    app.ask("command 44");
    see(&mut app, "rename card ");
    app.ask("select-all");
    app.ask(&format!("commit {}", LINE_OF_TEXT[0]));
    check_a_held_double_click(&mut app, "rename card ", None);
    press(&mut app, 0, ESCAPE);
    app.ask("command 57");
    see(&mut app, "picker card ");
    app.ask(&format!("commit {}", LINE_OF_TEXT[0]));
    check_a_held_double_click(&mut app, "picker card ", Some(54));
}

/// What is looked for in a review, and what its files are narrowed to, is
/// chosen by the pointer held over it: what is typed then takes its place.
#[test]
fn what_a_review_looks_for_and_shows_is_chosen_by_the_pointer() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("resize 1400 860");
    app.ask("review-changes");
    see(&mut app, "change-line 2 ");
    app.ask("command 8");
    for field in ["change search", "change filter"] {
        let says = |app: &mut App, words: &str| app.scene().lines().any(|line| line.starts_with(field) && line.split(" | ").next().is_some_and(|line| line.ends_with(words)));
        app.click(field);
        app.ask("commit alpha beta");
        until(|| says(&mut app, " alpha beta"));
        app.drag_and_type(field, 90, "gamma");
        until(|| says(&mut app, " gamma"));
        // A press alone puts the caret where it falls.
        let [x, y, _, height] = app.place_of(field);
        app.at_once(&[format!("mouse down 0 {} {}", x + 4, y + height / 2), format!("mouse up 0 {} {}", x + 4, y + height / 2), "commit to ".into()]);
        until(|| says(&mut app, " to gamma"));
    }
}

#[test]
fn a_name_is_clicked_and_dragged_in() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 44");
    see(&mut app, "rename card ");
    app.ask("select-all");
    app.ask("commit alpha beta gamma");
    // The field stands where the name does. Right of the text is its end,
    // and before its first letter its start.
    let [x, y, width, height] = rect_of(&app.scene(), "rename card ");
    let middle = height / 2;
    click_in(&mut app, "rename card ", (4, middle), 1);
    assert_eq!(said_in(&app.scene(), "rename card "), "|alpha beta gamma");
    click_in(&mut app, "rename card ", (width - 4, middle), 1);
    assert_eq!(said_in(&app.scene(), "rename card "), "alpha beta gamma|");
    click_in(&mut app, "rename card ", (30, middle), 2);
    assert_eq!(said_in(&app.scene(), "rename card "), "[alpha] beta gamma");
    app.ask(&format!("mouse down 0 {} {} 1", x + 4, y + middle));
    app.ask(&format!("mouse drag 0 {} {} 1", x + 900, y + 400));
    app.ask(&format!("mouse up 0 {} {} 1", x + 900, y + 400));
    assert_eq!(said_in(&app.scene(), "rename card "), "[alpha beta gamma]");
    // A click elsewhere keeps the name; the drag that ended there did not
    // put the field away.
    app.ask("click 4 600");
    until(|| !app.scene().contains("rename card "));
    until(|| app.scene().lines().any(|line| line.starts_with("tab 1 ") && line.ends_with(" alpha beta gamma")));
}

#[test]
fn a_setting_is_clicked_in_and_return_keeps_what_was_changed_inside_it() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 1");
    app.ask("settings terminal");
    until(|| app.scene().contains("setting folder "));
    // The first click opens the field with all of it selected.
    app.click("setting folder");
    until(|| app.scene().contains("field folder "));
    let field = |app: &mut App| {
        let scene = app.scene();
        let line = scene.lines().find_map(|line| line.strip_prefix("field folder ")).unwrap_or_default().to_string();
        line.splitn(5, ' ').nth(4).unwrap_or_default().to_string()
    };
    assert_eq!(field(&mut app), "selected ~");
    app.ask("commit /uzr/bin");
    click_in(&mut app, "field folder ", (4, 20), 1);
    assert_eq!(field(&mut app), "caret@0 /uzr/bin");
    press(&mut app, 0, RIGHT);
    press(&mut app, 0, RIGHT);
    press(&mut app, 0, DELETE);
    app.ask("commit s");
    assert_eq!(field(&mut app), "caret@3 /usr/bin");
    click_in(&mut app, "field folder ", (30, 20), 2);
    assert_eq!(field(&mut app), "selected@1-4 /usr/bin");
    press(&mut app, 0, RETURN);
    until(|| !app.scene().contains("field folder "));
    let settings = std::fs::read_to_string(host.0.join("config/settings")).unwrap();
    assert!(settings.contains("folder = /usr/bin"), "{settings}");
}

#[test]
fn the_find_bar_is_edited_and_copied_from_as_any_field() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 8");
    until(|| app.scene().contains("find bar "));
    let says = |app: &mut App| said_in(&app.scene(), "find bar ");
    app.ask("commit alpha be ga");
    // A click puts the cursor where it is, two select a word, a drag what
    // it goes over, and typing replaces that.
    click_in(&mut app, "find-card field ", (62, 26), 1);
    assert_eq!(says(&mut app), "|alpha be ga");
    click_in(&mut app, "find-card field ", (76, 26), 2);
    assert_eq!(says(&mut app), "[alpha] be ga");
    assert_eq!(copied(&mut app), "alpha");
    app.ask("commit delta");
    assert_eq!(says(&mut app), "delta| be ga");
    let [x, y, width, _] = rect_of(&app.scene(), "find-card field ");
    app.ask(&format!("mouse down 0 {} {} 1", x + 62, y + 26));
    app.ask(&format!("mouse drag 0 {} {} 1", x + width + 200, y + 300));
    app.ask(&format!("mouse up 0 {} {} 1", x + width + 200, y + 300));
    assert_eq!(says(&mut app), "[delta be ga]");
    // Select All is the bar's too. With nothing selected in it, Copy has
    // nothing of it to copy.
    press(&mut app, 0, LEFT);
    assert_eq!(says(&mut app), "|delta be ga");
    assert_eq!(copied(&mut app), "alpha");
    app.ask("select-all");
    assert_eq!(copied(&mut app), "delta be ga");
    // Find, while the bar is open, is for something else: what it says is
    // selected, to be typed over.
    press(&mut app, 0, RIGHT);
    app.ask("command 8");
    assert_eq!(says(&mut app), "[delta be ga]");
    app.ask("commit zeta");
    assert_eq!(says(&mut app), "zeta|");
}

#[test]
fn a_search_in_copy_mode_answers_the_keys_text_has_everywhere() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 53");
    until(|| app.scene().contains("Copy mode"));
    app.ask("key down 2c 0 2f 2f 3f");
    until(|| app.scene().lines().any(|line| line.starts_with("copy bar ") && line.ends_with(" /")));
    check(&mut app, "a search in copy mode", &LINE_OF_TEXT, "alpha be".len(), FIELD);
}

#[test]
fn a_list_goes_through_its_rows_and_its_text_with_keys_of_their_own() {
    let host = Client::new();
    let mut app = start_bare(&host);
    app.ask("command 57");
    see(&mut app, "picker card ");
    let says = |app: &mut App| said_in(&app.scene(), "picker card ");
    let chosen = |app: &mut App| app.picks().into_iter().find_map(|row| row.strip_prefix('*').map(str::to_owned)).unwrap();
    // Goes to an end of the rows, where a step further changes nothing.
    let goes = |app: &mut App, (held, key): (usize, Press), further: Press| {
        let before = chosen(app);
        press(app, held, key);
        let there = chosen(app);
        press(app, 0, further);
        (before != there, chosen(app) == there)
    };
    // With nothing typed, Home and End are the rows'.
    let first = chosen(&mut app);
    assert_eq!(goes(&mut app, (0, END), DOWN), (true, true));
    assert_eq!(goes(&mut app, (0, HOME), UP), (true, true));
    assert_eq!(chosen(&mut app), first);
    // With something typed they are the text's, and the rows have others.
    app.ask("commit te");
    let first = chosen(&mut app);
    press(&mut app, 0, HOME);
    assert_eq!((says(&mut app), chosen(&mut app)), ("|te".into(), first.clone()));
    let (top, bottom) = if cfg!(target_os = "macos") { ((COMMAND, UP), (COMMAND, DOWN)) } else { ((CONTROL, HOME), (CONTROL, END)) };
    assert_eq!(goes(&mut app, bottom, DOWN), (true, true));
    assert_eq!(goes(&mut app, top, UP), (true, true));
    assert_eq!((says(&mut app), chosen(&mut app)), ("|te".into(), first.clone()));
    // Moving in the text leaves the row chosen. Other text chooses anew.
    press(&mut app, 0, DOWN);
    let second = chosen(&mut app);
    press(&mut app, 0, RIGHT);
    assert_eq!((says(&mut app), chosen(&mut app)), ("t|e".into(), second.clone()));
    assert_ne!(second, first);
    // On a Mac ⌃N and ⌃P go through a list as they go through lines.
    if cfg!(target_os = "macos") {
        press(&mut app, CONTROL, (0x23, "p"));
        assert_eq!(chosen(&mut app), first);
        press(&mut app, CONTROL, (0x2d, "n"));
        assert_eq!(chosen(&mut app), second);
    }
    press(&mut app, 0, BACKSPACE);
    assert_eq!(says(&mut app), "|e");
    let first = chosen(&mut app);
    press(&mut app, 0, UP);
    assert_eq!(chosen(&mut app), first);
    // A press in the field puts the cursor there and runs nothing; what two
    // clicks select is what Copy gives, and what is typed replaces it.
    app.ask("select-all");
    assert_eq!(says(&mut app), "[e]");
    app.ask("commit new term");
    click_in(&mut app, "picker card ", (94, 54), 1);
    assert_eq!(says(&mut app), "|new term");
    click_in(&mut app, "picker card ", (104, 54), 2);
    assert_eq!(says(&mut app), "[new] term");
    assert_eq!(copied(&mut app), "new");
    app.ask("commit open");
    assert_eq!(says(&mut app), "open| term");
    // A drag that ends over a row does not run it.
    let [x, y, ..] = rect_of(&app.scene(), "picker card ");
    app.ask(&format!("mouse down 0 {} {} 1", x + 94, y + 54));
    app.ask(&format!("mouse drag 0 {} {} 1", x + 600, y + 160));
    app.ask(&format!("mouse up 0 {} {} 1", x + 600, y + 160));
    assert_eq!(says(&mut app), "[open term]");
    press(&mut app, 0, ESCAPE);
    press(&mut app, 0, ESCAPE);
    assert!(!app.scene().contains("picker card "));
}

/// Writes a text, cuts it and writes another: the one cut is what Copy
/// leaves, and the other is all there is.
#[track_caller]
fn cuts(app: &mut App, place: &str) {
    app.ask("select-all");
    app.ask("commit alpha beta");
    app.ask("select-all");
    press(app, PRIMARY, (0x07, "x"));
    // With nothing selected Copy leaves what was copied last. In a file it
    // gives the line's place.
    if place != "a file" {
        assert_eq!(copied(app), "alpha beta", "{place}");
    }
    app.ask("commit gamma");
    app.ask("select-all");
    assert_eq!(copied(app), "gamma", "{place}");
}

#[test]
fn cut_takes_what_is_selected_out_of_a_file_a_search_and_a_task() {
    let host = Client::new();
    let mut app = start(&host);
    // The review needs room for the search field beside both navigation buttons.
    app.ask("resize 1736 1133");
    cuts(&mut app, "a file");
    for (place, command, shows) in [
        ("the file's Find", 8, "file find"),
        ("a review's search", 8, "change search "),
    ] {
        if place == "a review's search" {
            app.ask("review-changes");
            see(&mut app, "change-line 2 ");
        }
        app.ask(&format!("command {command}"));
        until(|| app.scene().contains(shows));
        if place == "a review's search" {
            app.click("change search");
        }
        cuts(&mut app, place);
        // A file's search is cleared first and then put away. A review's is
        // put away at once, and then the review.
        for _ in 0..2 {
            press(&mut app, 0, ESCAPE);
        }
    }
    write_a_task(&mut app);
    cuts(&mut app, "a task");
}

/// A text beside the others that is not all UTF-8: it is only read, in a view
/// of its own, as one too large to be edited is.
fn only_read(host: &Client) {
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(&orbit).unwrap();
    std::fs::write(orbit.join("old.txt"), [&b"a line of an old file\n".repeat(20)[..], b"\xff\n"].concat()).unwrap();
}

/// In a file that is only read, Select All is of the field that has the keys,
/// of Find or of Go to Line, and else of the file.
#[test]
fn select_all_in_a_file_only_read_is_of_the_field_that_has_the_keys() {
    let host = Client::new();
    only_read(&host);
    let mut app = start(&host);
    app.click("explorer-file old.txt");
    see(&mut app, "\nfiles seen big ");
    for (command, words) in [(8, "an old"), (322, "12")] {
        app.ask(&format!("command {command}"));
        app.ask(&format!("commit {words}"));
        app.ask("select-all");
        assert_eq!(copied(&mut app), words);
        press(&mut app, 0, ESCAPE);
    }
    app.ask("select-all");
    assert!(copied(&mut app).starts_with("a line of an old file\na line"), "{}", app.scene());
}

/// Where the key of Find opens a field, the same with Shift opens nothing and
/// writes nothing; and in that field it selects nothing, so that what is
/// typed next stands after the words.
#[test]
fn the_key_of_find_with_shift_finds_nothing_in_a_file_a_review_settings_and_a_terminal() {
    let host = Client::new();
    only_read(&host);
    let mut app = start(&host);
    // Room for the review's search field.
    app.ask("resize 1736 1133");
    for (place, field) in [("a file", "file find"), ("a file only read", "files seen big"), ("a review", "change search"), ("Settings", "setting search"), ("a Terminal", "find bar")] {
        match place {
            "a file only read" => {
                app.click("explorer-file old.txt");
                see(&mut app, "\nfiles seen big ");
            }
            "a review" => {
                app.ask("review-changes");
                see(&mut app, "\nchange-line 2 ");
            }
            "Settings" => {
                app.ask("command 1");
                see(&mut app, "\nsetting search ");
            }
            // With the review away, and the files.
            "a Terminal" => {
                press(&mut app, 0, ESCAPE);
                until(|| !app.scene().contains("\nchange-line "));
                app.ask("command 7");
                until(|| !app.scene().contains("\nfiles seen big "));
                app.ask("command 7");
                until(|| !app.scene().contains("\nfiles-lines "));
            }
            _ => {}
        }
        // Settings has its field at all times, and it the keys once it finds.
        let finds = |app: &mut App| {
            let scene = app.scene();
            scene.lines().find(|line| line.starts_with(&format!("{field} "))).is_some_and(|line| match place {
                "Settings" => line.contains(" focus"),
                "a file only read" => !line.contains(" find none "),
                _ => true,
            })
        };
        assert!(!finds(&mut app), "{place}: {}", app.scene());
        press_find(&mut app, true);
        assert!(!finds(&mut app), "{place}: {}", app.scene());
        press_find(&mut app, false);
        until(|| finds(&mut app));
        app.ask("commit alpha");
        press_find(&mut app, true);
        app.ask("commit bet");
        app.ask("select-all");
        assert_eq!(copied(&mut app), "alphabet", "{place}");
        // The words go, and then the field: with Settings, whose field it is.
        while finds(&mut app) {
            press(&mut app, 0, ESCAPE);
        }
        if place == "a file" {
            app.ask("select-all");
            assert_eq!(copied(&mut app), "Original");
        }
    }
}

#[test]
fn cut_takes_what_is_selected_out_of_every_card() {
    let host = Client::new();
    let mut app = start_bare(&host);
    for (place, command, shows) in [
        ("finding in a terminal", 8, "find bar "),
        ("a name", 44, "rename card "),
        ("Search", 25, "picker card "),
        ("a setting", 1, "setting command "),
    ] {
        app.ask(&format!("command {command}"));
        if place == "a setting" {
            app.ask("settings terminal");
        }
        until(|| app.scene().contains(shows));
        if place == "a setting" {
            app.click("setting command");
            until(|| app.scene().contains("field command "));
        }
        cuts(&mut app, place);
        // Search is cleared by the first Escape.
        for _ in 0..if place == "Search" { 2 } else { 1 } {
            press(&mut app, 0, ESCAPE);
        }
    }
}
