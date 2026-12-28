//! The key that sends what is written in a chat: Return, or ⌘Return where the
//! person chose that in Settings, and Return is a new line then. Every press
//! there is, under both.
use super::talking::{COMMAND, DONE, OPTION, RUNNING, SHIFT, answer_of, approval, composer, open, play, press, takes_a_yes};
use super::*;

const RETURN: u16 = 0x24;
/// The number pad's.
const ENTER: u16 = 0x4c;
/// ⌘ as a person holds it on this system: Ctrl on Linux.
const HELD: usize = if cfg!(target_os = "linux") { 1 << 18 } else { COMMAND };

/// The two settings, and whether ⌘Return is what sends.
const BOTH: [(&str, bool); 2] = [("return", false), ("command-return", true)];

pub(super) fn set(host: &Client, lines: &str) {
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), lines).unwrap();
}

fn enter(app: &mut App, held: usize) {
    press(app, RETURN, held, ["\r"; 3]);
}

/// The message of the chat `id` that says `words`, as its program tells it.
fn told(host: &Client, id: &str, words: &str) -> Option<String> {
    host.ok(&["chat", "read", id, "--json"]).lines().find(|line| line.contains(&format!(r#""text":"{words}""#))).map(str::to_owned)
}

fn waits(host: &Client, id: &str, words: &str) -> bool {
    told(host, id, words).is_some_and(|line| line.contains(r#""state":"waiting""#))
}

/// What a button of the field says.
fn button(app: &mut App, name: &str) -> Option<String> {
    app.scene().lines().find(|line| line.starts_with(&format!("talk-dock {name} "))).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned())
}

/// With the agent at rest: Return sends, or is a new line as with ⇧; ⌘Return
/// sends under both, and Send says which does.
#[test]
fn return_sends_or_is_a_new_line_and_command_return_sends_by_both() {
    for (chosen, held) in BOTH {
        let host = Client::new();
        set(&host, &format!("send-with = {chosen}\n"));
        let id = play(&host, DONE);
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-said i1 ");
        app.ask("commit one");
        enter(&mut app, SHIFT);
        app.ask("commit two");
        if held {
            // The number pad's too, whose own character is no line's end.
            enter(&mut app, 0);
            app.ask("commit three");
            press(&mut app, ENTER, 0, ["\u{3}"; 3]);
            app.ask("commit four");
        }
        let words = if held { "one\\ntwo\\nthree\\nfour" } else { "one\\ntwo" };
        until(|| composer(&mut app) == words.replace("\\n", "⏎"));
        see(&mut app, "\ntalk-dock send ");
        let [x, y, width, height] = rect_of(&app.scene(), "talk-dock send ");
        app.ask(&format!("mouse move 0 {} {}", x + width / 2, y + height / 2));
        let tip = match (held, cfg!(target_os = "linux")) {
            (false, false) => "Send (↩)",
            (false, true) => "Send (Return)",
            (true, false) => "Send (⌘↩)",
            (true, true) => "Send (Ctrl+Return)",
        };
        until(|| app.ask("tip").contains(tip));
        assert!(told(&host, &id, words).is_none(), "sent already");
        enter(&mut app, if held { HELD } else { 0 });
        until(|| composer(&mut app).is_empty() && told(&host, &id, words).is_some());
        // ⌘Return sends under both.
        app.ask("commit and the notes");
        enter(&mut app, HELD);
        until(|| composer(&mut app).is_empty() && told(&host, &id, "and the notes").is_some());
    }
}

/// While the agent works ⌘Return, where it sends, does with the message what
/// was chosen for one sent then, and the other way has its button; Return is
/// a new line there too, and sends nothing.
#[test]
fn while_an_agent_works_command_return_does_what_was_chosen_and_the_button_the_other() {
    for (way, main, other) in [("adds", "Send Now", "Queue"), ("waits", "Queue", "Send Now")] {
        let host = Client::new();
        set(&host, &format!("send-with = command-return\nreturn-while-working = {way}\n"));
        let id = play(&host, RUNNING);
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-step i3 ");
        app.ask("commit Measure it");
        enter(&mut app, 0);
        app.ask("commit twice");
        until(|| composer(&mut app) == "Measure it⏎twice");
        see(&mut app, "\ntalk-dock other ");
        assert_eq!((button(&mut app, "send").as_deref(), button(&mut app, "other").as_deref()), (Some(main), Some(other)));
        enter(&mut app, HELD);
        until(|| told(&host, &id, "Measure it\\ntwice").is_some());
        assert_eq!(waits(&host, &id, "Measure it\\ntwice"), way == "waits", "{way}");
        until(|| composer(&mut app).is_empty());
        app.ask("commit Then the changelog");
        see(&mut app, "\ntalk-dock other ");
        app.click("talk-dock other");
        until(|| told(&host, &id, "Then the changelog").is_some());
        assert_eq!(waits(&host, &id, "Then the changelog"), way == "adds", "{way}");
    }
}

/// ⌘Return with nothing written sends the first message that waits now, and
/// Return takes the row of the open menu, under both.
#[test]
fn an_empty_field_and_an_open_menu_take_their_key_by_both() {
    for (chosen, held) in BOTH {
        let host = Client::new();
        set(&host, &format!("send-with = {chosen}\nreturn-while-working = waits\n"));
        let commands = r#"{"after":0,"commands":[{"name":"/bench","about":"Run the bench","hint":"which"}]}"#;
        let id = play(&host, &RUNNING.replacen('\n', &format!("\n{commands}\n"), 1));
        let mut app = open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-step i3 ");
        for words in ["Then the changelog", "And the old numbers"] {
            app.ask(&format!("commit {words}"));
            enter(&mut app, if held { HELD } else { 0 });
            until(|| waits(&host, &id, words));
        }
        until(|| composer(&mut app).is_empty());
        enter(&mut app, HELD);
        until(|| !waits(&host, &id, "Then the changelog"));
        assert!(waits(&host, &id, "And the old numbers"), "{chosen}");
        // The menu's row is taken; Return again sends it, or is a new line.
        app.ask("commit /ben");
        see(&mut app, "\ntalk-dock menu-0 ");
        until(|| button(&mut app, "menu-0").is_some_and(|row| row.contains("/bench")));
        enter(&mut app, 0);
        until(|| composer(&mut app) == "/bench " && !app.scene().contains("\ntalk-dock menu-0 "));
        enter(&mut app, 0);
        until(|| composer(&mut app) == if held { "/bench ⏎" } else { "" });
    }
}

/// Over an approval with words in the field ⌘Return allowed: where it is what
/// sends, those words go with the no and nothing is allowed. With the field
/// empty it allows, and Return alone never does. So it is with ⌥⌘Return,
/// which sends everywhere: only over an empty field it allows for good.
#[test]
fn over_an_approval_command_return_sends_the_words_and_allows_nothing_where_it_sends() {
    for (chosen, held) in BOTH {
        for (written, more) in [("Run only the idle bench", 0), ("", 0), ("Run only the idle bench", OPTION), ("", OPTION)] {
            let host = Client::new();
            set(&host, &format!("send-with = {chosen}\n"));
            let id = play(&host, &approval(0));
            let mut app = open(&host);
            app.ask("focus in");
            see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
            takes_a_yes(&mut app, "i3");
            if !written.is_empty() {
                app.ask(&format!("commit {written}"));
                until(|| composer(&mut app) == written);
            }
            if held {
                // A new line, as in any field.
                enter(&mut app, 0);
                std::thread::sleep(std::time::Duration::from_millis(300));
                assert_eq!((answer_of(&host, &id, "i3"), composer(&mut app)), (None, format!("{written}⏎")));
                press(&mut app, 0x33, 0, ["\u{7f}"; 3]);
                until(|| composer(&mut app) == written);
            }
            enter(&mut app, HELD | more);
            until(|| answer_of(&host, &id, "i3").is_some());
            let answer = answer_of(&host, &id, "i3").unwrap();
            let choice = match (written.is_empty(), more != 0) {
                (true, true) => "always",
                (false, true) => "deny",
                (false, false) if held => "deny",
                _ => "allow",
            };
            assert!(answer.contains(&format!(r#""choice":"{choice}""#)), "{chosen}, {written:?}: {answer}");
            assert_eq!(answer.contains(r#""words":"Run only the idle bench""#), choice == "deny", "{chosen}: {answer}");
            until(|| composer(&mut app) == if choice == "deny" { "" } else { written });
        }
    }
}

/// Words begun before the approval came wait their turn by the key that
/// sends, and the approval goes on asking.
#[test]
fn words_begun_before_an_approval_wait_their_turn_by_the_key_that_sends() {
    let host = Client::new();
    set(&host, "send-with = command-return\n");
    let first = r#"{"after":0,"hold":true,"set":[{"id":"i0","kind":"ask","turn":"i2","of":"allow","title":"Begin?","code":"true","choices":[{"id":"allow","name":"Allow","main":true}],"state":"open"}]}"#;
    // Time enough to write in, on a computer that has much to do as well.
    let mut script: Vec<String> = approval(3000).lines().map(str::to_owned).collect();
    script.insert(3, first.to_owned());
    let id = play(&host, &(script.join("\n") + "\n"));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i0 ");
    host.ok(&["chat", "answer", &id, "i0", "allow"]);
    until(|| !app.scene().contains("\ntalk-ask i0 "));
    app.ask("commit Then the changelog");
    see(&mut app, "\ntalk-ask i3 ");
    takes_a_yes(&mut app, "i3");
    enter(&mut app, HELD);
    until(|| waits(&host, &id, "Then the changelog"));
    assert_eq!(answer_of(&host, &id, "i3"), None);
    until(|| composer(&mut app).is_empty() && app.scene().contains("\ntalk-ask i3 "));
}

/// The key is chosen in Settings beside what a message does while an agent
/// works, said in a line under them, and counts in an open chat at once.
#[test]
fn the_key_that_sends_is_chosen_in_settings_and_counts_at_once() {
    let host = Client::new();
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    app.ask("settings chat");
    let named = if cfg!(target_os = "linux") { "Ctrl+Return" } else { "⌘Return" };
    let line = |app: &mut App| app.scene().lines().find(|line| line.starts_with("setting-line send-with ")).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).unwrap_or_default();
    assert!(line(&mut app).starts_with("Return sends, "), "{}", app.scene());
    let menu = app.menu_from("setting send-with");
    assert!(menu.iter().any(|item| item.contains(named)), "{menu:?}");
    app.choose(named);
    until(|| std::fs::read_to_string(host.0.join("config/settings")).unwrap_or_default().contains(if cfg!(target_os = "linux") { "send-with = control-return\n" } else { "send-with = command-return\n" }));
    until(|| line(&mut app) == format!("Return makes a new line, {named} sends."));
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\nsetting card "));
    app.ask("commit one");
    enter(&mut app, 0);
    app.ask("commit two");
    until(|| composer(&mut app) == "one⏎two");
    enter(&mut app, HELD);
    until(|| told(&host, &id, "one\\ntwo").is_some());
}
