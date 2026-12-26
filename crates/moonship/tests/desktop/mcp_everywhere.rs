//! The MCP servers of several computers on one page: which server is where,
//! put there or taken away with a press, and never by itself. What may be a
//! key goes with a person's yes of that moment.
use super::mcp_page::{Answers, EVERY, Pictures, agents, kept, line, page, press, private, reads, says, window, write};
use super::setting_up::{Computers, Has};
use super::*;
use crate::stand_ins::program;

const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
const RIGHT: u16 = 0x7c;
const SPACE: u16 = 0x31;

const KEY: &str = "made-up-secret-0001";

/// Two computers with Claude Code and Pi, and a server's program on both.
fn two() -> Pair {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        agents(host);
        std::fs::write(host.0.join("server.pl"), include_str!("../../src/mcp_list/client/server.pl")).unwrap();
        program(&host.0.join(".local/bin/notes-server"), &format!("#!/bin/sh\nexec perl '{0}/server.pl' new '{0}/asked'\n", host.0.display()));
    }
    pair
}

/// A computer's list with these servers, each as its file has it.
fn has(host: &Client, servers: &[&str]) {
    private(&host.0.join("config/mcp-servers"), &format!(r#"{{"mcp":1,"servers":[{}],"own":{{}},"written":[]}}"#, servers.join(",")));
}

fn server(name: &str, command: &str, variables: &str, revision: u32) -> String {
    format!(r#"{{"name":"{name}","command":["{command}"],"variables":{{{variables}}},"hidden":[],"off":[],"revision":{revision}}}"#)
}

/// The page with every computer, once studio told its list, too.
fn everywhere(app: &mut App) {
    app.ask("settings mcp-servers");
    see(app, "\nmcp-computer 1 studio");
    app.click("mcp-button tab-all");
    see(app, " tab=all ");
}

/// Waits until the cell of a server on a computer stands so.
#[track_caller]
fn stands(app: &mut App, cell: &str, word: &str) -> String {
    let start = format!("mcp-cell {cell} ");
    let deadline = patience();
    loop {
        let now = line(app, &start);
        if now.split(' ').nth(2) == Some(word) {
            return now;
        }
        assert!(std::time::Instant::now() < deadline, "{cell} is never {word}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn there(pair: &Pair) -> String {
    std::fs::read_to_string(pair.there.0.join("config/mcp-servers")).unwrap_or_default()
}

/// A press puts one server on one computer, where it is tried at once, and
/// another takes it away with the question Remove has. Nothing else goes, and
/// nothing by itself.
#[test]
fn a_press_puts_a_server_on_another_computer_and_nothing_else_does() {
    let pair = two();
    has(&pair.here, &[&server("notes", "notes-server", "", 1), &server("other", "other-server", "", 1)]);
    let mut app = window(&pair.here);
    everywhere(&mut app);
    stands(&mut app, "notes@studio", "empty");
    stands(&mut app, "notes@local", "untried");
    assert_eq!(there(&pair), "", "nothing goes by itself");
    press(&mut app, "cell-notes@studio");
    let works = stands(&mut app, "notes@studio", "works");
    assert!(works.ends_with("| notes on studio: works, 3 tools"), "{works}");
    assert!(there(&pair).contains("notes-server") && !there(&pair).contains("other"), "{}", there(&pair));
    stands(&mut app, "other@studio", "empty");
    // From the keyboard: along the row, and Space.
    app.click("mcp-button tab-all");
    send_key(&mut app, RIGHT, 0);
    send_key(&mut app, RIGHT, 0);
    send_key(&mut app, RIGHT, 0);
    assert!(line(&mut app, "mcp-button cell-notes@studio ").contains(" focus"), "{}", app.scene());
    send_key(&mut app, SPACE, 0);
    see(&mut app, " Remove notes from studio?\n");
    app.click("mcp-remove remove");
    stands(&mut app, "notes@studio", "empty");
    assert!(!there(&pair).contains("notes-server") && kept(&pair.here).contains("notes-server"));
    // One that is not connected any more is dim, and a press says so.
    pair.run(&["bridge", "disconnect", "studio"]);
    stands(&mut app, "notes@studio", "away");
    press(&mut app, "cell-notes@studio");
    see(&mut app, "studio is not connected.");
}

/// What may be a key is named before it goes, and goes with a yes alone; one
/// that is something else there is replaced on its revision, after a question.
/// No value is ever on the page.
#[test]
fn a_key_goes_to_another_computer_with_a_yes_and_another_server_is_replaced_with_one() {
    let pair = two();
    let key = format!(r#""NOTES_TOKEN":"{KEY}""#);
    has(&pair.here, &[&server("notes", "notes-server", &key, 1), &server("tracker", "notes-server", "", 1)]);
    has(&pair.there, &[&server("tracker", "other-server", "", 6)]);
    let mut app = window(&pair.here);
    everywhere(&mut app);
    stands(&mut app, "notes@studio", "empty");
    let asks = |app: &mut App| {
        press(app, "cell-notes@studio");
        see(app, " Put notes on studio?\n");
        see(app, "notes has a key, NOTES_TOKEN. It goes to studio over your own connection and is kept there as here.");
        assert!(!app.scene().contains(KEY));
    };
    asks(&mut app);
    // It came by itself: a Return on its way answers nothing.
    send_key(&mut app, RETURN, 0);
    app.click("mcp-along cancel");
    until(|| !app.scene().contains("\nmcp-along "));
    assert!(!there(&pair).contains("notes"), "{}", there(&pair));
    asks(&mut app);
    app.click("mcp-along without");
    stands(&mut app, "notes@studio", "lacks");
    assert!(there(&pair).contains("NOTES_TOKEN") && !there(&pair).contains(KEY), "{}", there(&pair));
    // Its cell leads to where the key is written there.
    press(&mut app, "cell-notes@studio");
    see(&mut app, " tab=1 chosen=row-notes\n");
    says(&mut app, "It lacks NOTES_TOKEN here. Write it below.");
    press(&mut app, "remove");
    app.click("mcp-remove remove");
    app.click("mcp-button tab-all");
    stands(&mut app, "notes@studio", "empty");
    asks(&mut app);
    app.click("mcp-along along");
    stands(&mut app, "notes@studio", "works");
    assert!(there(&pair).contains(KEY));
    // Something else that has its name.
    let other = stands(&mut app, "tracker@studio", "different");
    assert!(other.ends_with(": other-server"), "{other}");
    press(&mut app, "cell-tracker@studio");
    see(&mut app, " Replace tracker on studio?\n");
    see(&mut app, "studio has another tracker: other-server.");
    assert!(there(&pair).contains("other-server"), "not before it is said");
    app.click("mcp-along along");
    stands(&mut app, "tracker@studio", "works");
    let now: String = there(&pair).split_whitespace().collect();
    assert!(!now.contains("other-server") && now.contains(r#""revision":7"#), "changed on its revision, not added anew: {now}");
    assert!(!app.scene().contains(KEY), "{}", app.scene());
}

/// A key that is typed anew here is offered to those that have the one
/// before, and goes there once that is pressed and said.
#[test]
fn a_change_goes_to_those_that_have_it_as_it_was_once_it_is_pressed() {
    let pair = two();
    let notes = server("notes", "notes-server", &format!(r#""NOTES_TOKEN":"{KEY}""#), 1);
    has(&pair.here, &[&notes]);
    has(&pair.there, &[&notes]);
    let mut app = window(&pair.here);
    everywhere(&mut app);
    press(&mut app, "tab-0");
    see(&mut app, "\nmcp-field name ");
    // Both are read, and are the same.
    stands(&mut app, "notes@studio", "untried");
    until(|| !app.scene().contains("\nmcp-comparing "));
    write(&mut app, "value-0", "made-up-secret-0002");
    send_key(&mut app, RETURN, 0);
    says(&mut app, "studio still has it as it was.");
    assert!(kept(&pair.here).contains("made-up-secret-0002") && !there(&pair).contains("made-up-secret-0002"));
    press(&mut app, "change-there");
    see(&mut app, " Change notes on studio?\n");
    assert!(!app.scene().contains("\nmcp-along without "), "without its key nothing of it is changed: {}", app.scene());
    app.click("mcp-along along");
    until(|| there(&pair).contains("made-up-secret-0002"));
    until(|| !app.scene().contains("\nmcp-button change-there "));
    assert!(!app.scene().contains("made-up-secret"), "{}", app.scene());
}

/// The form goes to the computer whose tab it is, until a person ticks
/// another; what one of them refuses is said for that one, and the form stays
/// for it alone.
#[test]
fn the_form_goes_where_it_is_ticked_and_stays_for_the_computer_that_refused_it() {
    let pair = Pair::new();
    let answers = Answers::of(&pair.here, EVERY);
    let mut app = window(&pair.here);
    page(&mut app, &answers);
    see(&mut app, "\nmcp-computer 1 studio");
    app.click("mcp-button tab-1");
    app.click("mcp-button add");
    see(&mut app, " form\n");
    reads(&mut app, "mcp-on studio ", " on | studio");
    assert!(line(&mut app, "mcp-on local ").contains(" off "), "no other is ticked beforehand: {}", app.scene());
    app.click("mcp-button cancel");
    app.click("mcp-button tab-all");
    app.click("mcp-button add");
    see(&mut app, " form\n");
    until(|| line(&mut app, "mcp-on local ").contains(" on "));
    assert!(line(&mut app, "mcp-on studio ").contains(" off "), "{}", app.scene());
    let added = EVERY.replace(r#""added": []"#, r#""added": ["events"]"#).replace(r#""name": "new""#, r#""name": "events""#);
    answers.say("add.local", &added);
    answers.say("add.studio", "no: The disk is full.");
    app.ask("paste https://events.example.com/mcp");
    press(&mut app, "on-studio");
    press(&mut app, "save");
    let told = |computer: &str| answers.asked().lines().filter(|line| line.starts_with(&format!("{computer} add ")) && line.contains("https://events.example.com/mcp")).count();
    until(|| told("local") == 1 && told("studio") == 1);
    says(&mut app, "studio: The disk is full.");
    // What this one's agents are asked names it, now that there are two.
    let place = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    see(&mut app, &format!(" Add events to Antigravity's own list on {place}?\n"));
    answers.say("allow", EVERY);
    app.click("mcp-own dont-add");
    until(|| !app.scene().contains("\nmcp-own "));
    assert!(line(&mut app, "mcp-on studio ").contains(" on ") && line(&mut app, "mcp-on local ").contains(" off "), "{}", app.scene());
    answers.say("add.studio", &added);
    press(&mut app, "save");
    until(|| !app.scene().contains(" form\n"));
    assert_eq!((told("local"), told("studio")), (1, 2), "{}", answers.asked());
}

/// The pictures of all computers' servers, as `mcp_page::Pictures` says.
#[test]
#[ignore]
fn pictures_of_all_computers() {
    let pictures = Pictures::new();
    // The list of a computer without these servers.
    let without = |names: &[&str]| {
        let mut list = EVERY.to_owned();
        for name in names {
            let from = list.find(&format!("{{\n      \"name\": \"{name}\"")).unwrap_or_else(|| panic!("{name} is no server of the list"));
            let to = from + list[from..].find("\n    },\n").expect("the end of it") + "\n    },\n".len();
            list.replace_range(from..to, "");
        }
        list
    };
    for (count, others) in [(2, &[("studio", Has::This)][..]), (5, &[("studio", Has::This), ("pc", Has::This), ("barn", Has::Earlier("0.37")), ("shed", Has::This)][..])] {
        let lab = Computers::new(others);
        if count > 2 {
            lab.away("shed", true);
        }
        let answers = Answers::of(&lab.here, EVERY);
        answers.say("list.studio", &without(&["postgres", "sentry", "moved", "notion", "tracker"]));
        answers.say("list.pc", &without(&["github", "linear", "figma", "new", "slow", "memory"]));
        answers.say("list.barn", "no: This Moonship does not know that of MCP servers.");
        // One that lacks its key there, and one that is another.
        let file = std::fs::read_to_string(answers.0.join("mcp-servers")).unwrap();
        private(&answers.0.join("mcp-servers.studio"), &file.replace(r#""GITHUB_TOKEN": "$GITHUB_TOKEN""#, r#""GITHUB_TOKEN": """#).replace("mcp-server-time", "other-server-time"));
        let mut app = lab.window();
        page(&mut app, &answers);
        see(&mut app, if count > 2 { "\nmcp-computer 3 " } else { "\nmcp-computer 1 " });
        app.click("mcp-button tab-all");
        stands(&mut app, "github@studio", "lacks");
        stands(&mut app, "new@studio", "different");
        pictures.take(&mut app, &format!("all-{count}"));
        press(&mut app, "cell-tracker@studio");
        see(&mut app, " Put tracker on studio?\n");
        pictures.take(&mut app, &format!("asks-key-{count}"));
        send_key(&mut app, ESCAPE, 0);
        press(&mut app, "cell-new@studio");
        see(&mut app, " Replace new on studio?\n");
        pictures.take(&mut app, &format!("asks-replace-{count}"));
        send_key(&mut app, ESCAPE, 0);
        press(&mut app, "cell-postgres@studio");
        see(&mut app, " Put postgres on studio?\n");
        pictures.take(&mut app, &format!("asks-place-{count}"));
        send_key(&mut app, ESCAPE, 0);
        answers.say("add.studio", "");
        press(&mut app, "cell-notion@studio");
        stands(&mut app, "notion@studio", "going");
        pictures.take(&mut app, &format!("all-going-{count}"));
        answers.say("add.studio", "no: Its list could not be changed: another program changes it at the moment.");
        see(&mut app, "studio: Its list could not be changed");
        pictures.take(&mut app, &format!("all-refused-{count}"));
        app.click("mcp-button tab-0");
        press(&mut app, "row-github");
        see(&mut app, "\nmcp-field name ");
        pictures.take(&mut app, &format!("panel-{count}"));
        press(&mut app, "row-playwright");
        see(&mut app, "\nmcp-field name ");
        press(&mut app, "remove");
        see(&mut app, "\nmcp-remove ");
        pictures.take(&mut app, &format!("asks-remove-{count}"));
        send_key(&mut app, ESCAPE, 0);
        app.click("mcp-button add");
        see(&mut app, " form\n");
        app.ask("paste claude mcp add notes -e NOTES_TOKEN=made-up-secret-0001 -- npx -y notes-server");
        press(&mut app, "on-studio");
        pictures.take(&mut app, &format!("form-{count}"));
    }
    // One that was changed here, and studio has it as it was.
    let pair = two();
    let notes = server("notes", "notes-server", &format!(r#""NOTES_TOKEN":"{KEY}""#), 1);
    has(&pair.here, &[&notes]);
    has(&pair.there, &[&notes]);
    let mut app = window(&pair.here);
    everywhere(&mut app);
    press(&mut app, "tab-0");
    see(&mut app, "\nmcp-field name ");
    stands(&mut app, "notes@studio", "untried");
    until(|| !app.scene().contains("\nmcp-comparing "));
    write(&mut app, "value-0", "made-up-secret-0002");
    send_key(&mut app, RETURN, 0);
    says(&mut app, "studio still has it as it was.");
    pictures.take(&mut app, "changed");
    press(&mut app, "change-there");
    see(&mut app, " Change notes on studio?\n");
    pictures.take(&mut app, "asks-change");
}
