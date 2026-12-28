//! The card on which an agent asks for a key: its fields take keys once they
//! are pressed, and what is given there is in the agent's file and nowhere
//! else, neither in the chat nor in what the window tells or keeps.
use super::talking::{DONE, composer, open, press};
use super::*;

const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
/// ⌘ as a field takes it on this system.
const HELD: usize = if cfg!(target_os = "linux") { 1 << 18 } else { 1 << 20 };

/// A chat whose agent runs `commands` beside it, in a shell: its Terminal, and
/// the file with what they said.
pub(super) fn beside(host: &Client, commands: &str) -> (String, std::path::PathBuf) {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let (script, out, exe) = (host.0.join("chat.jsonl"), host.0.join("out"), env!("CARGO_BIN_EXE_moonship"));
    std::fs::write(&script, DONE).unwrap();
    let run = host.0.join("r");
    let line = format!(
        "moonship() {{ MOONSHIP_RUNTIME_DIR='{run}' '{exe}' \"$@\"; }}; {{ until [ -S '{run}/chat/'\"$MOONSHIP_TERMINAL\".sock ]; do sleep 0.05; done; {commands}; }} > '{}' 2>/dev/null & exec '{exe}' chat --play '{}'",
        out.display(),
        script.display(),
        run = run.display()
    );
    let opened = host.command(&["open", "--", "/bin/sh", "-c", &line]).current_dir(folder).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    (String::from_utf8(opened.stdout).unwrap().trim().to_owned(), out)
}

/// A chat whose agent asks for a key with `words`.
fn asks(host: &Client, words: &str) -> (String, std::path::PathBuf) {
    beside(host, &format!("moonship secret ask {words}; echo \"exit $?\""))
}

/// What the command said, once it ended.
pub(super) fn ended(out: &std::path::Path) -> String {
    let said = || std::fs::read_to_string(out).unwrap_or_default();
    until(|| said().contains("exit "));
    said()
}

/// The files of the lab that hold `words`.
fn holding(host: &Client, words: &str) -> Vec<std::path::PathBuf> {
    let (mut found, mut folders) = (Vec::new(), vec![host.0.clone(), host.lab()]);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (path, kind) = (entry.path(), entry.file_type().unwrap());
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && std::fs::read(&path).is_ok_and(|all| all.windows(words.len()).any(|some| some == words.as_bytes())) {
                found.push(path);
            }
        }
    }
    found
}

/// Types `words`, a key each, as a person does.
pub(super) fn types(app: &mut App, words: &str) {
    for letter in words.chars() {
        let letter = letter.to_string();
        press(app, if letter == " " { 0x31 } else { 0x00 }, 0, [&letter; 3]);
    }
}

/// The line of a field of the card: how much stands in it.
fn field(app: &mut App, name: &str) -> String {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with(&format!("talk-key {name} "))).unwrap_or_else(|| panic!("no field {name}: {scene}"));
    line.splitn(7, ' ').nth(6).unwrap().to_owned()
}

/// Gives a field of the card the keys, by a press on it: a card takes none as
/// it only just comes.
fn keys_to(app: &mut App, name: &str) {
    until(|| {
        app.click(&format!("talk-key {name}"));
        field(app, name).ends_with(" keys")
    });
}

#[test]
fn a_key_given_on_its_card_is_in_the_agents_file_alone() {
    let host = Client::new();
    let (id, out) = asks(&host, "'npm token' --why 'to publish orbit' --url https://www.npmjs.com/settings");
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-key NPM_TOKEN ");
    let scene = app.scene();
    assert!(scene.contains(" to publish orbit | npmjs.com\n") && scene.contains(" secret npm token question "), "{scene}");
    // Whoever writes as the card comes writes a message.
    types(&mut app, "hello ");
    assert_eq!((field(&mut app, "NPM_TOKEN").as_str(), composer(&mut app).as_str()), ("secret 0 letters", "hello "));
    keys_to(&mut app, "NPM_TOKEN");
    types(&mut app, "hunter2");
    app.ask("commit -Qx7");
    assert_eq!((field(&mut app, "NPM_TOKEN").as_str(), composer(&mut app).as_str()), ("secret 11 letters keys", "hello "));
    // Nothing of it goes to the clipboard, by a key or by the menu.
    app.ask("paste -and more");
    let before = app.ask("pasteboard");
    for (code, letter) in [(0x00, "a"), (0x08, "c"), (0x07, "x")] {
        press(&mut app, code, HELD, [letter; 3]);
    }
    app.ask("select-all");
    assert!(!app.ask("copy").contains("hunter2") && app.ask("pasteboard") == before);
    assert_eq!(field(&mut app, "NPM_TOKEN"), "secret 20 letters keys");
    // Its eye shows it, to the one who looks.
    app.click("talk-card eye-1");
    assert!(field(&mut app, "NPM_TOKEN").ends_with(" open"));
    assert!(!app.scene().contains("hunter2"));
    press(&mut app, RETURN, 0, ["\r"; 3]);
    let said = ended(&out);
    let path = std::path::PathBuf::from(said.strip_suffix("\nexit 0\n").unwrap_or_else(|| panic!("{said}")));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "hunter2-Qx7-and more");
    see(&mut app, "Kept private: npm token");
    let scene = app.scene();
    assert!(!scene.contains("\ntalk-key ") && !scene.contains("hunter2"), "{scene}");
    // What is typed next is the message's again.
    types(&mut app, "you");
    until(|| composer(&mut app) == "hello you");
    assert!(!host.ok(&["chat", "read", &id, "--json"]).contains("hunter2"));
    drop(app);
    assert_eq!(holding(&host, "hunter2"), [path]);
}

/// A key is no message: pasted into the field as an agent asks for one, it
/// goes to its card, and gone it is as if it was never pasted.
#[test]
fn a_key_pasted_into_the_message_is_given_on_the_card() {
    const KEY: &str = "npm_AbCDeFgHiJkLmNoPqRsTuVwXyZ0123456789";
    let host = Client::new();
    let (_, out) = asks(&host, "'user' --plain 'npm token' --why 'to publish orbit'");
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-key NPM_TOKEN ");
    app.ask("paste words of a message ");
    app.ask(&format!("paste {KEY}"));
    assert_eq!((field(&mut app, "NPM_TOKEN").as_str(), composer(&mut app).as_str()), ("secret 40 letters keys", "words of a message "));
    // Return leads to what is still to be given, and gives it with the last.
    press(&mut app, RETURN, 0, ["\r"; 3]);
    until(|| field(&mut app, "USER") == "plain 0 letters keys");
    types(&mut app, "ada");
    press(&mut app, RETURN, 0, ["\r"; 3]);
    let said = ended(&out);
    let of = |name: &str| said.lines().find_map(|line| line.strip_prefix(&format!("{name}="))).map(std::path::PathBuf::from).unwrap_or_else(|| panic!("{said}"));
    assert_eq!((std::fs::read_to_string(of("USER")).unwrap(), std::fs::read_to_string(of("NPM_TOKEN")).unwrap()), ("ada".to_owned(), KEY.to_owned()));
    see(&mut app, "Kept private: user and npm token");
    drop(app);
    assert_eq!(holding(&host, KEY), [of("NPM_TOKEN")]);
}

/// Two devices show it. The first answer counts, and what somebody was
/// typing on the other lands nowhere.
#[test]
fn declined_on_another_device_as_one_types_nothing_of_it_lands_in_the_message() {
    let host = Client::new();
    let (id, out) = asks(&host, "'npm token' --why 'to publish orbit'");
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-key NPM_TOKEN ");
    keys_to(&mut app, "NPM_TOKEN");
    types(&mut app, "hunt");
    let scene = app.scene();
    let ask = scene.lines().find_map(|line| line.strip_prefix("talk-key-why ")).unwrap().split(' ').next().unwrap().to_owned();
    host.ok(&["chat", "answer", &id, &ask, "decline"]);
    // Typed on, letter by letter, over the card's end.
    let deadline = patience();
    while app.scene().contains("\ntalk-key ") {
        types(&mut app, "e");
        assert!(std::time::Instant::now() < deadline);
    }
    types(&mut app, "r2");
    press(&mut app, RETURN, 0, ["\r"; 3]);
    assert_eq!(ended(&out), "declined\nexit 3\n");
    let scene = app.scene();
    assert!(scene.contains("nothing you typed on its card was kept") && scene.contains("Declined: npm token"), "{scene}");
    assert_eq!(composer(&mut app), "");
    std::thread::sleep(std::time::Duration::from_millis(900));
    types(&mut app, "a message");
    until(|| composer(&mut app) == "a message");
    drop(app);
    assert_eq!(holding(&host, "hunt"), Vec::<std::path::PathBuf>::new());
}

/// In a low and narrow window the field with the keys stays in sight, and Esc
/// gives them back to the message.
#[test]
fn in_a_low_window_the_card_shows_the_field_that_has_the_keys() {
    let host = Client::new();
    let (_, _out) = asks(&host, "'database user' --plain 'database password' 'one-time code' --optional --why 'to read the tables of the orbit database before the release'");
    let mut app = open(&host);
    app.ask("focus in");
    app.ask("resize 760 420");
    see(&mut app, "\ntalk-key DATABASE_PASSWORD ");
    let tab = |app: &mut App| press(app, 0x30, 0, ["\t"; 3]);
    keys_to(&mut app, "DATABASE_USER");
    for name in ["DATABASE_PASSWORD", "ONE_TIME_CODE", "DATABASE_USER"] {
        tab(&mut app);
        until(|| field(&mut app, name).ends_with(" keys"));
        let scene = app.scene();
        let (at, card) = (rect_of(&scene, &format!("talk-key {name} ")), rect_of(&scene, "talk-composer "));
        assert!(at[3] >= 28 && at[1] + at[3] <= card[1] + card[3], "{name}: {at:?} {card:?}\n{scene}");
    }
    press(&mut app, ESCAPE, 0, ["\u{1b}"; 3]);
    until(|| !field(&mut app, "DATABASE_USER").ends_with(" keys"));
    types(&mut app, "hello");
    until(|| composer(&mut app) == "hello");
}
