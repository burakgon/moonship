//! Resume a Conversation…: the conversations the agents of the computer in
//! front keep, found from the "+" of the tabs, the File menu and Search, and
//! resumed where they were, never twice. Stand-ins take the agents' places,
//! with homes made up here.
use super::*;
use crate::made_up::{agent, agy_conversation, chat_journal, claude, claude_conversation, codex_conversation, now, started};
use std::fs;

const ONE: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
const TWO: &str = "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e";
const HELD: &str = "9c4a6f5d-be71-4c8d-8fa0-3b4c5d6e7f80";
const AGY: &str = "1d2c3b4a-5f6e-4d7c-8b9a-0f1e2d3c4b5a";
/// A chat had here, by the name of its journal.
const CHAT: &str = "0123456789abcdef0123456789abcdef";

const MINUTE: u64 = 60_000;
const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
const DOWN: u16 = 0x7d;
const RIGHT: u16 = 0x7c;

/// What the File menu's item is called and gives, with its key: ⌘Y.
const MENU_ITEM: &str = "item Resume a Conversation…\tcommand:\ty\t100000\t83";

/// What the menu of one offers besides going on with it, whose agent keeps it
/// in a file of its own; what its submenu has stands at the end.
const REST: [&str; 5] = ["Delete…", "Link", "ID", "Resume Command", "Path of Its Record"];

/// The key Search names for it.
const KEY: &str = if cfg!(target_os = "macos") { "⌘Y" } else { "Ctrl+Shift+Y" };

/// A folder of the made-up home, as its agents name it.
fn folder(host: &Client, name: &str) -> String {
    let path = host.0.join(name);
    fs::create_dir_all(&path).unwrap();
    path.canonicalize().unwrap().to_str().unwrap().to_owned()
}

/// Claude Code, Codex and Antigravity here; the project Orbit, with a shell
/// in front, and the folder Atlas, which is none; a conversation of each
/// agent, the newest those of Orbit.
fn made_up(host: &Client) -> (String, String, String) {
    for name in ["claude", "codex", "agy"] {
        if name == "claude" {
            claude(&host.0);
        } else {
            agent(&host.0, name);
        }
        // Also where the window's shells look, as a login shell would.
        install_in(host, name, &format!("#!/bin/sh\nexec \"$HOME/.local/bin/{name}\" \"$@\"\n"));
    }
    let (orbit, atlas) = (folder(host, "Orbit"), folder(host, "Atlas"));
    terminal_in(host, "Orbit", "Shell");
    let now = now();
    claude_conversation(&host.0, &orbit, ONE, "Fix the flaky bridge test", "Flaky bridge test", now - 12 * MINUTE);
    let codex = codex_conversation(&host.0, &orbit, "Rename the socket", now - 180 * MINUTE, 1);
    claude_conversation(&host.0, &atlas, TWO, "Draw the picker", "Picker drawing", now - 2 * 1440 * MINUTE);
    agy_conversation(&host.0, &atlas, AGY, &[("Smaller previews", now - 35 * 1440 * MINUTE)]);
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{orbit:?}:{{"hasTrustDialogAccepted":true}},{atlas:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    (orbit, atlas, codex)
}

/// The window, its agents opening as chats.
fn window(host: &Client) -> App {
    window_on(host, "local.Orbit")
}

/// The same, once this row of its list is in front.
fn window_on(host: &Client, row: &str) -> App {
    fs::create_dir_all(host.0.join("config")).unwrap();
    fs::write(host.0.join("config/settings"), "agents-open-as = chat\n").unwrap();
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 860");
    until(|| app.row(row).is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    app
}

/// Waits until the conversations are there, as many as `rows`.
#[track_caller]
fn listed(app: &mut App, rows: usize) -> Vec<String> {
    see(app, "\nsearch conversations ");
    let deadline = patience();
    loop {
        let picks = app.picks();
        if picks.len() == rows {
            return picks;
        }
        assert!(std::time::Instant::now() < deadline, "{picks:#?}\n{}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The conversation `id` the computer says is open, in its Terminal.
fn open_in(host: &Client, id: &str) -> Option<String> {
    let list = host.ok(&["projects", "conversations"]);
    let at = list.find(&format!(r#""id":"{id}""#))?;
    let row = &list[at..list[at..].find('}')? + at];
    Some(row.split_once(r#""terminal":"#)?.1.to_owned())
}

#[test]
fn a_conversation_is_found_from_the_plus_the_file_menu_and_search_and_goes_on_where_it_was() {
    let host = Client::new();
    let (orbit, atlas, codex) = made_up(&host);
    let mut app = window(&host);
    // Before the agents, Antigravity among them; how they open at the foot.
    until(|| app.new_tab().iter().any(|row| row == "Resume a Conversation…"));
    let rows = app.new_tab();
    assert_eq!(rows[..5], ["Terminal", "Resume a Conversation…", "Claude Code", "Codex", "Antigravity"], "{rows:?}");
    see(&mut app, "\npicker-open-as chat ");
    app.pick("Resume a Conversation…");
    let rows = [
        "*Flaky bridge test | Claude Code | 12m",
        "Rename the socket | Codex | 3h",
        "[Other projects]",
        "Picker drawing | Claude Code · Atlas | 2d",
        "Smaller previews | Antigravity · Atlas | 5w",
    ];
    assert_eq!(listed(&mut app, 5), rows);
    maybe_save_frame(&mut app, &host.0, "resume-a-conversation");
    // Return: as agents open, here as a chat, in its own folder.
    send_key(&mut app, RETURN, 0);
    until(|| open_in(&host, ONE).is_some());
    let chat = open_in(&host, ONE).unwrap();
    until(|| app.scene().contains(&format!("\npane {chat} ")));
    assert!(!started(&host.0).contains(ONE), "Claude Code starts with the next message: {}", started(&host.0));
    // The File menu has it under New Tab, with its key.
    let menus = app.ask("menus").replace("\\n", "\n");
    let file: Vec<&str> = menus.lines().skip_while(|line| *line != "ok menu File" && *line != "menu File").skip(1).take_while(|line| !line.starts_with("menu ")).collect();
    let at = file.iter().position(|line| line.starts_with(MENU_ITEM)).unwrap_or_else(|| panic!("{file:#?}"));
    assert!(file[at - 1].starts_with("item New Tab\t"), "{file:#?}");
    app.ask("command 83");
    assert_eq!(listed(&mut app, 5)[0], "*Flaky bridge test | Claude Code | Open");
    // → offers what can be: here as a chat or in a Terminal.
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, RIGHT, 0);
    assert_eq!(app.menu(), [&["Resume as a Chat", "Resume in a Terminal"][..], &REST].concat());
    app.choose("Resume in a Terminal");
    until(|| started(&host.0).contains(&format!("codex resume {codex} in {orbit}\n")));
    // Its folder is no project, and is none by it.
    app.ask("command 83");
    listed(&mut app, 5);
    for _ in 0..2 {
        send_key(&mut app, DOWN, 0);
    }
    send_key(&mut app, RIGHT, 0);
    assert_eq!(app.menu(), [&["Resume as a Chat", "Resume in a Terminal"][..], &REST].concat());
    app.choose("Resume in a Terminal");
    until(|| started(&host.0).contains(&format!("claude --resume {TWO} in {atlas}\n")));
    until(|| app.scene().lines().any(|line| line.starts_with("temp local.Atlas ") && line.contains(" front ")));
    // Atlas in front, its own come first. One open in a tab leads there:
    // nothing starts twice.
    let tabs = host.ok(&["layout"]).matches("tab ").count();
    app.ask("command 83");
    let rows = [
        "*Picker drawing | Claude Code | Open",
        "Smaller previews | Antigravity | 5w",
        "[Other projects]",
        "Flaky bridge test | Claude Code · Orbit | Open",
        "Rename the socket | Codex · Orbit | Open",
    ];
    assert_eq!(listed(&mut app, 5), rows);
    // Antigravity's goes on in its own program only, and none of its has a
    // file of its own: nothing else is offered.
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, RIGHT, 0);
    assert_eq!(app.menu(), ["Resume in a Terminal", "Link", "ID", "Resume Command"]);
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, RETURN, 0);
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains(&format!("\npane {chat} ")));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), tabs);
    assert_eq!(started(&host.0).lines().count(), 2, "{}", started(&host.0));
}

/// Under the field of a chat in which nothing was said yet stand the
/// conversations of its agent in that folder, the newest first. They go as
/// soon as something is written, and are there again with an empty field; ↓
/// and Return go on with one, and so does a press, in place of the empty chat.
#[test]
fn a_new_chat_offers_the_old_conversations_of_its_agent_under_its_field() {
    let host = Client::new();
    let (orbit, ..) = made_up(&host);
    claude_conversation(&host.0, &orbit, HELD, "Sort the list", "List sorting", now() - 31 * MINUTE);
    let mut app = window(&host);
    let rows = |app: &mut App| -> Vec<String> {
        let scene = app.scene();
        scene.lines().filter_map(|line| line.strip_prefix("talk-dock resume-")).filter(|line| !line.starts_with("all ")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
    };
    let new_chat = |app: &mut App| {
        until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
        app.pick("Claude Code");
        until(|| rows(app).len() == 2);
    };
    new_chat(&mut app);
    // Codex's of this folder is another agent's, Atlas's of another folder.
    assert_eq!(rows(&mut app), ["claude | Flaky bridge test | 12m", "claude | List sorting | 31m"]);
    let tabs = |app: &mut App| super::pages::tabs(app).0;
    let before = tabs(&mut app);
    app.ask("commit h");
    until(|| rows(&mut app).is_empty());
    send_key(&mut app, 0x33, 0); // Delete
    until(|| rows(&mut app).len() == 2);
    // By the keys: the second of them.
    send_key(&mut app, DOWN, 0);
    until(|| rows(&mut app)[0].ends_with(" | lit"));
    send_key(&mut app, DOWN, 0);
    until(|| rows(&mut app)[1].ends_with(" | lit"));
    send_key(&mut app, RETURN, 0);
    until(|| open_in(&host, HELD).is_some());
    let chat = open_in(&host, HELD).unwrap();
    until(|| app.scene().contains(&format!("\ntalk-composer {chat} ")) && tabs(&mut app).len() == before.len());
    assert!(rows(&mut app).is_empty(), "one that something was said in offers none: {}", app.scene());
    // By a press; the one that is open is no longer among them.
    app.ask("resize 1280 860");
    until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
    app.pick("Claude Code");
    until(|| rows(&mut app) == ["claude | Flaky bridge test | 12m"]);
    app.click("talk-dock resume-0");
    until(|| open_in(&host, ONE).is_some());
    until(|| tabs(&mut app).len() == before.len() + 1);
    // Closed, it is one to go on with for the next empty chat at once.
    host.ok(&["close", &open_in(&host, ONE).unwrap()]);
    until(|| tabs(&mut app).len() == before.len());
    until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
    app.pick("Claude Code");
    until(|| rows(&mut app).len() == 1);
    assert!(rows(&mut app)[0].starts_with("claude | Flaky bridge test | "), "{:?}", rows(&mut app));
    // All of them are behind the word at the end of their heading.
    app.click("talk-dock resume-all");
    see(&mut app, "\nsearch conversations ");
}

/// A person copied the file of a conversation to another account and has the
/// first one open still. An empty chat of the other account offers its copy
/// under its field, and a press goes on with it there, beside that one.
#[test]
fn a_new_chat_offers_the_copy_its_account_has_of_one_that_is_open_in_another() {
    let host = Client::new();
    let (orbit, ..) = made_up(&host);
    let mut profiles = String::new();
    for name in ["Work", "Home"] {
        let home = host.0.join(format!("of-{name}"));
        claude_conversation(&home, &orbit, HELD, "Sort the list", "List sorting", now() - 31 * MINUTE);
        profiles += &format!("[claude@{}]\nname = {name}\nhome = {}\n", name.to_lowercase(), home.join(".claude").display());
    }
    fs::create_dir_all(host.0.join("config")).unwrap();
    fs::write(host.0.join("config/profiles"), profiles).unwrap();
    let open = |profile: &str| -> Option<String> {
        let list = host.ok(&["projects", "conversations"]);
        let row = list.split(r#"{"agent":"#).find(|row| row.contains(HELD) && row.contains(&format!(r#""profile":"{profile}""#)))?;
        Some(row.split_once(r#""terminal":"#)?.1.split(',').next()?.to_owned())
    };
    host.ok(&["projects", "resume", "claude", HELD, "chat", "through", "claude@work"]);
    until(|| open("claude@work").is_some());
    let mut app = window(&host);
    until(|| app.new_tab().iter().any(|row| row == "Claude Code · Home"));
    app.pick("Claude Code · Home");
    let rows = |app: &mut App| -> Vec<String> {
        let scene = app.scene();
        scene.lines().filter_map(|line| line.strip_prefix("talk-dock resume-")).filter(|line| !line.starts_with("all ")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
    };
    // Its own first; that of the usual account says whose it is.
    until(|| rows(&mut app).len() == 2);
    let shown = rows(&mut app);
    assert!(shown[0].starts_with("claude | Flaky bridge test | Claude Code · 1") && shown[1].starts_with("claude | List sorting | 3"), "{shown:?}");
    let work = open("claude@work").unwrap();
    app.click("talk-dock resume-1");
    until(|| open("claude@home").is_some());
    let home = open("claude@home").unwrap();
    assert_eq!((home != work, open("claude@work")), (true, Some(work)));
    until(|| app.scene().contains(&format!("\ntalk-composer {home} ")));
    assert!(host.ok(&["layout"]).lines().any(|line| line == format!("profile {home} claude@home")));
}

#[test]
fn the_list_to_resume_from_is_as_tall_as_its_conversations_and_its_top_stays() {
    let host = Client::new();
    claude(&host.0);
    let orbit = folder(&host, "Orbit");
    terminal_in(&host, "Orbit", "Shell");
    let mut app = window(&host);
    app.ask("command 83");
    see(&mut app, "\nsearch-note 0 0 0 0 No conversations to resume here yet");
    // The field and the line that says so.
    let none = list_card(&mut app);
    assert_eq!(none[3], list_height(none[2], 0, 0), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    // As many rows as there are, and never more than fit: those scroll.
    let now = now();
    let mut made = 0;
    for (more, rows) in [(2, 2), (10, 10)] {
        for n in made..made + more {
            let id = format!("6f1d3c2a-8b4e-4f5a-9c7d-{n:012x}");
            claude_conversation(&host.0, &orbit, &id, "Draw it", &format!("Picker step {n}"), now - (n + 1) * MINUTE);
        }
        made += more;
        app.ask("command 83");
        listed(&mut app, rows);
        let card = list_card(&mut app);
        assert_eq!((card[1], card[3]), (none[1], list_height(card[2], rows, 0)), "{}", app.scene());
        send_key(&mut app, ESCAPE, 0);
    }
    assert_eq!(made, 12);
}

#[test]
fn search_finds_conversations_by_their_words_a_few_among_the_rest_and_antigravity_too() {
    let host = Client::new();
    let (orbit, ..) = made_up(&host);
    for n in 1..=8 {
        let id = format!("0c1d2e3f-0000-4000-8000-00000000000{n}");
        claude_conversation(&host.0, &orbit, &id, "Draw it", &format!("Picker step {n}"), now() - n * MINUTE);
    }
    terminal_in(&host, "Picker notes", "Notes");
    host.ok(&["focus", "1"]);
    let mut app = window(&host);
    app.search("picker");
    until(|| app.picks().contains(&"[Conversations]".to_owned()));
    let picks = app.picks();
    let talks: Vec<&String> = picks.iter().skip_while(|row| *row != "[Conversations]").skip(1).take_while(|row| !row.starts_with('[')).collect();
    // As many of each kind as leave the others in sight.
    assert_eq!(talks.len(), 6, "{picks:?}");
    assert!(picks.contains(&"[Workspaces]".to_owned()) && talks[0].starts_with("Picker step 1 | Claude Code | "), "{picks:?}");
    // The words first, then Search.
    send_key(&mut app, ESCAPE, 0);
    send_key(&mut app, ESCAPE, 0);
    app.search("resume");
    assert!(app.picks().iter().any(|row| row.trim_start_matches('*') == format!("Resume a Conversation… | File | {KEY}")), "{:?}", app.picks());
    send_key(&mut app, ESCAPE, 0);
    send_key(&mut app, ESCAPE, 0);
    // Antigravity, which Moonship does not set up, in both forms.
    app.search("antigravity");
    let picks = app.picks();
    assert!(picks.iter().any(|row| row.trim_start_matches('*') == "Antigravity as a chat"), "{picks:?}");
    app.pick("Antigravity in a Terminal");
    until(|| started(&host.0) == format!("agy  in {orbit}\n"));
}

#[test]
fn search_open_before_the_projects_are_known_has_the_conversations_where_they_belong() {
    let host = Client::new();
    made_up(&host);
    // As soon as there is a window.
    let mut app = App::start(&host, &["app", "--control"]);
    app.search("flaky");
    until(|| app.picks().iter().any(|row| row.trim_start_matches('*') == "Flaky bridge test | Claude Code | 12m"));
    send_key(&mut app, ESCAPE, 0);
    send_key(&mut app, ESCAPE, 0);
    app.ask("command 83");
    assert_eq!(listed(&mut app, 5)[..2], ["*Flaky bridge test | Claude Code | 12m", "Rename the socket | Codex | 3h"]);
    // Another project is in front when the list comes again.
    terminal_in(&host, "Atlas", "Other");
    host.ok(&["focus", "2"]);
    until(|| app.row("local.Atlas").is_some_and(|row| row.front));
    terminal_in(&host, "Orbit", "Third");
    until(|| app.picks()[..2] == ["*Picker drawing | Claude Code | 2d", "Smaller previews | Antigravity | 5w"]);
}

#[test]
fn one_that_runs_elsewhere_says_so_and_starts_nothing_and_an_empty_home_says_so_too() {
    let host = Client::new();
    claude(&host.0);
    let orbit = folder(&host, "Orbit");
    terminal_in(&host, "Orbit", "Shell");
    let mut app = window(&host);
    app.ask("command 83");
    see(&mut app, "\nsearch-note 0 0 0 0 No conversations to resume here yet\n");
    app.ask("commit flaky");
    see(&mut app, "\nsearch-note 0 0 0 0 Nothing found\n");
    send_key(&mut app, ESCAPE, 0);
    send_key(&mut app, ESCAPE, 0);
    // A Claude Code outside Moonship has it, as its file of sessions says.
    claude_conversation(&host.0, &orbit, HELD, "Held elsewhere", "Held elsewhere", now() - 3 * MINUTE);
    let mut elsewhere = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    fs::create_dir_all(host.0.join(".claude/sessions")).unwrap();
    fs::write(host.0.join(format!(".claude/sessions/{}.json", elsewhere.id())), format!(r#"{{"pid":{},"sessionId":"{HELD}","cwd":{orbit:?},"kind":"interactive"}}"#, elsewhere.id())).unwrap();
    app.ask("command 83");
    assert_eq!(listed(&mut app, 1), ["*Held elsewhere | Claude Code | Running"]);
    // It can be named still, and why it is not deleted is said there.
    send_key(&mut app, RIGHT, 0);
    assert_eq!(app.menu(), REST);
    assert!(app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" off Delete…")), "{}", app.scene());
    send_key(&mut app, RETURN, 0);
    see(&mut app, " This conversation is running outside Moonship. Resume it once it has ended there.\n");
    let _ = elsewhere.kill();
    let _ = elsewhere.wait();
    assert!(started(&host.0).is_empty(), "{}", started(&host.0));
}

#[test]
fn the_conversations_of_every_computer_are_in_one_list_and_each_goes_on_on_its_own() {
    let pair = Pair::new();
    let (_, atlas, _) = made_up(&pair.there);
    claude(&pair.here.0);
    let notes = folder(&pair.here, "Notes");
    terminal_in(&pair.here, "Notes", "Shell");
    claude_conversation(&pair.here.0, &notes, HELD, "Sort the notes", "Sort the notes", now() - 60 * MINUTE);
    let field = folder(&pair.here, "Field");
    claude_conversation(&pair.here.0, &field, AGY, "Draw the map", "Draw the map", now() - 60 * MINUTE);
    let mut app = window_on(&pair.here, "local.Notes");
    until(|| app.row("studio.Orbit").is_some());
    app.ask("command 83");
    // The project in front first; then all others by when they were used,
    // each with its computer where that is another.
    let rows = [
        "*Sort the notes | Claude Code | 1h",
        "[Other projects]",
        "Flaky bridge test | Claude Code · Orbit · studio | 12m",
        "Draw the map | Claude Code · Field | 1h",
        "Rename the socket | Codex · Orbit · studio | 3h",
        "Picker drawing | Claude Code · Atlas · studio | 2d",
        "Smaller previews | Antigravity · Atlas · studio | 5w",
    ];
    assert_eq!(listed(&mut app, 7), rows);
    maybe_save_frame(&mut app, &pair.here.0, "resume-from-every-computer");
    // One is found by its computer and its agent, and goes on there: that
    // computer comes in front.
    app.ask("commit studio claude picker");
    until(|| app.picks() == ["*Picker drawing | Claude Code · Atlas · studio | 2d"]);
    send_key(&mut app, RIGHT, 0);
    assert_eq!(app.menu(), [&["Resume as a Chat", "Resume in a Terminal"][..], &REST].concat());
    app.choose("Resume in a Terminal");
    until(|| started(&pair.there.0).contains(&format!("claude --resume {TWO} in {atlas}\n")));
    see(&mut app, "active-computer studio ");
    assert!(started(&pair.here.0).is_empty(), "{}", started(&pair.here.0));
    // Return on one that is open leads to its tab, and nothing starts twice.
    app.ask("command 83");
    app.ask("commit sort the notes");
    until(|| app.picks().len() == 1);
    send_key(&mut app, RETURN, 0);
    see(&mut app, "active-computer local ");
    until(|| open_in(&pair.here, HELD).is_some());
    app.ask("command 83");
    app.ask("commit picker drawing");
    until(|| app.picks() == ["*Picker drawing | Claude Code · Atlas · studio | Open"]);
    let tabs = pair.there.ok(&["layout"]).matches("tab ").count();
    send_key(&mut app, RETURN, 0);
    see(&mut app, "active-computer studio ");
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), tabs);
    assert_eq!(started(&pair.there.0).lines().count(), 1, "{}", started(&pair.there.0));
}

/// How it is called is copied from its row and from its tab, and one that is
/// closed is deleted there, once its person said so.
#[test]
fn one_is_copied_by_its_id_its_command_and_its_record_and_deleted_once_it_is_said() {
    let host = Client::new();
    let (orbit, _, codex) = made_up(&host);
    let mut app = window(&host);
    app.ask("command 83");
    listed(&mut app, 5);
    let offers = |app: &mut App, offer: &str| {
        send_key(app, RIGHT, 0);
        until(|| !app.menu().is_empty());
        app.choose(offer);
    };
    offers(&mut app, "Link");
    until(|| app.ask("pasteboard").trim() == format!("ok “Flaky bridge test” (moonship chat read claude:{ONE})"));
    offers(&mut app, "ID");
    until(|| app.ask("pasteboard").trim() == format!("ok {ONE}"));
    offers(&mut app, "Resume Command");
    until(|| app.ask("pasteboard").trim() == format!("ok cd {orbit} && claude --resume {ONE}"));
    offers(&mut app, "Path of Its Record");
    until(|| app.ask("pasteboard").trim().ends_with(&format!("/{ONE}.jsonl")));
    // The same from the tab of one that is open; there is none to delete.
    app.pick("Rename the socket");
    until(|| open_in(&host, &codex).is_some());
    let terminal = open_in(&host, &codex).unwrap();
    until(|| app.scene().contains(&format!("\npane {terminal} ")));
    // Which conversation a tab has is told a moment after the tab.
    let mut menu = vec![];
    until(|| {
        menu = app.menu_of(&format!("tab {terminal}"));
        menu.contains(&"Resume Command".to_owned()) || {
            send_key(&mut app, ESCAPE, 0);
            false
        }
    });
    assert!(menu.ends_with(&REST[1..].iter().map(|item| (*item).to_owned()).collect::<Vec<_>>()) && !menu.contains(&"Delete…".to_owned()), "{menu:?}");
    app.choose("Resume Command");
    until(|| app.ask("pasteboard").trim() == format!("ok cd {orbit} && codex resume {codex}"));
    app.menu_of(&format!("tab {terminal}"));
    app.choose("Link");
    until(|| app.ask("pasteboard").trim().ends_with(&format!("(moonship chat read codex:{codex})")));
    app.ask("command 83");
    listed(&mut app, 5);
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, RIGHT, 0);
    assert_eq!(app.menu()[..2], ["Show Its Tab", "Delete…"]);
    maybe_save_frame(&mut app, &host.0, "conversation-menu");
    send_key(&mut app, 0x7e, 0);
    // Asked first, with its name; Escape keeps it.
    offers(&mut app, "Delete…");
    see(&mut app, " Delete “Flaky bridge test”?\n");
    maybe_save_frame(&mut app, &host.0, "conversation-delete");
    send_key(&mut app, ESCAPE, 0);
    assert_eq!(listed(&mut app, 5)[0], "*Flaky bridge test | Claude Code | 12m");
    offers(&mut app, "Delete…");
    see(&mut app, "\nconversation confirm ");
    app.click("conversation confirm");
    // Its row leaves, the next one is gone to, and the list stays open.
    until(|| app.picks().len() == 4);
    assert_eq!(app.picks()[0], "*Rename the socket | Codex | Open");
    see(&mut app, "Deleted “Flaky bridge test”");
    assert!(host.lab().join("trash").join(format!("{ONE}.jsonl")).exists());
    assert!(!host.ok(&["projects", "conversations"]).contains(ONE));
    // One that was opened meanwhile is not deleted, and why is said.
    app.ask("commit picker");
    until(|| app.picks().len() == 1);
    host.ok(&["projects", "resume", "claude", TWO, "chat"]);
    offers(&mut app, "Delete…");
    see(&mut app, "\nconversation confirm ");
    app.click("conversation confirm");
    see(&mut app, "This conversation is open in a tab. Close that first.");
    assert!(host.ok(&["projects", "conversations"]).contains(TWO));
}

/// What the card of the look says, a line each, under where it stands.
fn look(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let place = scene.lines().filter_map(|line| line.strip_prefix("look ")).filter_map(|line| line.rsplit(' ').next());
    let lines = scene.lines().filter_map(|line| line.strip_prefix("look-line ")).filter_map(|line| line.splitn(5, ' ').nth(4));
    place.chain(lines).map(str::to_owned).collect()
}

#[test]
fn a_look_at_the_one_gone_to_says_what_it_was_about_before_it_goes_on() {
    let pair = Pair::new();
    let (orbit, ..) = made_up(&pair.here);
    let path = folder(&pair.there, "Field");
    claude_conversation(&pair.there.0, &path, HELD, "Draw the map", "Draw the map", now() - 60 * MINUTE);
    // More was said in the first, and a file was changed in it.
    let more = [
        format!(r#"{{"type":"assistant","cwd":{orbit:?},"message":{{"role":"assistant","content":[{{"type":"text","text":"The **timer** was too short."}},{{"type":"tool_use","id":"t1","name":"Edit","input":{{"file_path":"{orbit}/src/bridge.rs"}}}}]}}}}"#),
        format!(r#"{{"type":"user","cwd":{orbit:?},"message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t1","content":"ok"}}]}}}}"#),
        format!(r#"{{"type":"user","cwd":{orbit:?},"message":{{"role":"user","content":"And the other one?"}}}}"#),
    ];
    let folder_name: String = orbit.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let file = pair.here.0.join(".claude/projects").join(folder_name).join(format!("{ONE}.jsonl"));
    let had = fs::read_to_string(&file).unwrap();
    fs::write(&file, had + &more.join("\n") + "\n").unwrap();
    let mut app = window(&pair.here);
    until(|| app.row("studio.Field").is_none() && app.scene().contains("computer-way studio online"));
    app.ask("command 83");
    // That of the other computer in its place, or under that computer's name
    // where it told of it only after the list was there.
    until(|| app.picks().iter().any(|row| row.starts_with("Draw the map ")));
    // The one chosen as the list opens.
    until(|| look(&mut app).iter().any(|line| line == "Changed Files"));
    let says = look(&mut app);
    assert_eq!(says[..3], ["beside", "Flaky bridge test", "Claude Code · Orbit"], "{says:#?}");
    let after = |name: &str| says.iter().position(|line| line == name).map(|at| says[at + 1].as_str());
    assert_eq!((after("First Message"), after("Last Answer")), (Some("Fix the flaky bridge test"), Some("The timer was too short.")), "{says:#?}");
    assert_eq!((after("Your Last Message"), after("Changed Files")), (Some("And the other one?"), Some("src/bridge.rs")), "{says:#?}");
    assert!(says[3].starts_with("Began ") && says[3..].join(" ").contains("4 messages"), "{says:#?}");
    maybe_save_frame(&mut app, &pair.here.0, "look-beside");
    // The one under the pointer, on its own computer; and it stays once the
    // pointer is on the card, where a press does nothing.
    let at = app.scene().lines().find(|line| line.starts_with("pick ") && line.contains("Draw the map")).unwrap().to_owned();
    let n: Vec<i32> = at.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("mouse move 0 {} {}", n[0] + n[2] / 2, n[1] + n[3] / 2));
    until(|| look(&mut app).iter().any(|line| line == "Done."));
    assert_eq!(look(&mut app)[1..3], ["Draw the map", "Claude Code · Field · studio"]);
    let [x, y, w, h] = rect_of(&app.scene(), "look card ");
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    app.ask(&format!("mouse down 0 {} {}", x + w / 2, y + h / 2));
    app.ask(&format!("mouse up 0 {} {}", x + w / 2, y + h / 2));
    assert_eq!(look(&mut app)[1], "Draw the map");
    // A key goes on from the row chosen.
    send_key(&mut app, DOWN, 0);
    until(|| look(&mut app).get(1).is_some_and(|line| line == "Rename the socket"));
    // Where there is no room beside the list it is under it; a row that is
    // no conversation has none.
    app.ask("resize 900 640");
    until(|| look(&mut app).first().is_some_and(|place| place == "under"));
    maybe_save_frame(&mut app, &pair.here.0, "look-under");
    send_key(&mut app, ESCAPE, 0);
    app.ask("resize 1280 860");
    app.search("");
    until(|| !app.picks().is_empty());
    assert_eq!(look(&mut app), [""; 0]);
}

#[test]
fn another_computer_lists_and_resumes_its_own_and_an_earlier_one_says_to_update() {
    let pair = Pair::new();
    let (_, atlas, _) = made_up(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 860");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("command 83");
    let rows = listed(&mut app, 5);
    assert_eq!(rows[3], "Picker drawing | Claude Code · Atlas | 2d", "{rows:?}");
    for _ in 0..2 {
        send_key(&mut app, DOWN, 0);
    }
    send_key(&mut app, RETURN, 0);
    until(|| started(&pair.there.0).contains(&format!("claude --resume {TWO} in {atlas}\n")));
    assert!(started(&pair.here.0).is_empty());
    drop(app);
    // A computer of 0.22: not offered, and said why where asked for.
    let pair = Pair::earlier("0.22");
    made_up(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 860");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    until(|| app.new_tab().iter().any(|row| row == "Codex"));
    let rows = app.new_tab();
    assert!(rows.contains(&"Codex".to_owned()) && !rows.contains(&"Resume a Conversation…".to_owned()), "{rows:?}");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    app.ask("command 83");
    see(&mut app, "\nsearch-note 0 0 0 0 Update Moonship on studio to resume conversations there.\n");
}

/// The project Orbit, with a shell in front; a conversation of Claude Code
/// about a flaky test, and a chat had here with Gemini CLI, whose own
/// records are not read: its tab is gone, and of its many messages the first
/// ones and the last are of jitter, and one is a log whose lines read alike.
fn talked(host: &Client) {
    claude(&host.0);
    install_in(host, "claude", "#!/bin/sh\nexec \"$HOME/.local/bin/claude\" \"$@\"\n");
    install_in(host, "gemini", "#!/bin/sh\necho gemini \"$@\" >> \"$HOME/started\"\nexec /bin/sleep 600\n");
    let orbit = folder(host, "Orbit");
    terminal_in(host, "Orbit", "Shell");
    let words = |n: usize| match n {
        0 => "Quiet the import".to_owned(),
        3 => "1. Add **jitter**, so that a hundred clients do not come at once".to_owned(),
        4 => "How much jitter?".to_owned(),
        6 => ["[worker-1]", "[worker-2]", "[worker-3]"].map(|worker| format!("{worker} error: the port is busy")).join("\n"),
        139 => "With jitter it is quiet".to_owned(),
        n => format!("Step {n}"),
    };
    let words: Vec<String> = (0..140).map(words).collect();
    let said: Vec<(bool, &str)> = words.iter().enumerate().map(|(n, words)| (n % 2 == 0, words.as_str())).collect();
    chat_journal(&host.0, &orbit, CHAT, "gemini", "g-1", &said, now() - 3 * MINUTE, "");
    claude_conversation(&host.0, &orbit, ONE, "Why does the retry fail at night?", "Flaky bridge test", now() - 12 * MINUTE);
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{orbit:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
}

/// Searches for `words` and presses the row that begins so, once what was
/// said is found.
#[track_caller]
fn press_said(app: &mut App, words: &str, row: &str) {
    app.search(words);
    until(|| app.picks().iter().any(|pick| pick.trim_start_matches('*').starts_with(row)));
    app.pick(row);
}

/// Waits until the find bar of the chat in Terminal `id` shows a match in
/// the item `at`.
#[track_caller]
fn found_at(app: &mut App, id: &str, at: &str) {
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("talk-find {id} ")) && line.contains(&format!(" at {at} ")) && !line.ends_with(" drawn 0")));
}

#[test]
fn what_was_said_is_found_whoever_the_agent_was_and_a_press_opens_it_at_the_very_words() {
    let host = Client::new();
    talked(&host);
    let mut app = window(&host);
    // The chat is one of the conversations; it opens as itself alone, and no
    // command resumes it.
    app.ask("command 83");
    assert_eq!(listed(&mut app, 2), ["*Quiet the import | Gemini CLI | 3m", "Flaky bridge test | Claude Code | 12m"]);
    send_key(&mut app, RIGHT, 0);
    assert_eq!(app.menu(), ["Resume as a Chat", "Delete…", "Link", "ID", "Path of Its Record"]);
    send_key(&mut app, ESCAPE, 0);
    // Found by what was said alone: under its head, each with who said it.
    app.search("jitter");
    until(|| app.picks().iter().any(|row| row.contains("Quiet the import")));
    let picks = app.picks();
    let from = picks.iter().position(|row| row == "[Said in conversations]").unwrap_or_else(|| panic!("{picks:?}"));
    let mut said: Vec<&str> = picks[from + 1..].iter().map(|row| row.trim_start_matches('*')).collect();
    said.sort_unstable();
    assert_eq!(said, [
        "1. Add jitter, so that a hundred clients do not come at once | Gemini CLI · Quiet the import | 3m",
        "How much jitter? | You · Quiet the import | 3m",
        "With jitter it is quiet | Gemini CLI · Quiet the import | 3m",
    ]);
    maybe_save_frame(&mut app, &host.0, "said-in-conversations");
    // Its message is far before the last ones, which alone are told at
    // first: they come until it is there. Its agent is not started to read.
    app.pick("1. Add jitter, so that a hundred clients do not come at once");
    until(|| open_in(&host, CHAT).is_some());
    let chat = open_in(&host, CHAT).unwrap();
    found_at(&mut app, &chat, "i3");
    see(&mut app, &format!("\ntalk-find {chat} 0 0 0 0 1 of 3 at i3 0 "));
    assert!(app.scene().lines().any(|line| line.starts_with("find bar ") && line.ends_with(" text jitter")), "{}", app.scene());
    maybe_save_frame(&mut app, &host.0, "opened-at-what-was-said");
    assert!(!started(&host.0).contains("gemini"), "{}", started(&host.0));
    // Open, in a tab behind another: that tab comes to the front, at the
    // words of the row pressed now.
    host.ok(&["focus", "1"]);
    until(|| app.scene().contains("\npane 1 "));
    let tabs = host.ok(&["layout"]).matches("tab ").count();
    press_said(&mut app, "how much jitter", "How much jitter?");
    found_at(&mut app, &chat, "i4");
    assert_eq!((open_in(&host, CHAT).unwrap(), host.ok(&["layout"]).matches("tab ").count()), (chat.clone(), tabs));
    // Of a log whose lines read alike, the first is found, and gone to.
    press_said(&mut app, "port is busy", "[worker-1] error: the port is busy");
    see(&mut app, &format!("\ntalk-find {chat} 0 0 0 0 2 of 4 at i6 0 "));
    // An agent's own conversation, closed, the same.
    press_said(&mut app, "at night", "Why does the retry fail at night?");
    until(|| open_in(&host, ONE).is_some());
    let claudes = open_in(&host, ONE).unwrap();
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("talk-find {claudes} ")) && line.contains(" 1 of 1 at ")));
    assert!(app.scene().lines().any(|line| line.starts_with("find bar ") && line.ends_with(" text night")), "{}", app.scene());
}

/// Words typed at once are for the conversation that opens: they are in its
/// field, and no find bar takes the next ones.
#[test]
fn what_is_typed_while_a_conversation_found_opens_goes_to_it_and_its_find_bar_stays_away() {
    let host = Client::new();
    talked(&host);
    let mut app = window(&host);
    app.search("much jitter");
    until(|| app.picks().iter().any(|row| row.trim_start_matches('*').starts_with("How much jitter?")));
    let press = app.press_on_pick("How much jitter?");
    app.at_once(&[press, "commit Half of it".into()]);
    until(|| open_in(&host, CHAT).is_some());
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.ends_with(" Half of it")));
    app.ask("commit , then");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.ends_with(" Half of it, then")));
    assert!(!app.scene().contains("\nfind bar "), "{}", app.scene());
}

#[test]
fn where_nothing_is_found_it_says_what_was_searched_and_an_older_computer_what_it_does_not_search() {
    let host = Client::new();
    talked(&host);
    let mut app = window(&host);
    app.ask("command 83");
    listed(&mut app, 2);
    app.ask("commit thundering herd");
    see(&mut app, concat!(
        "\nsearch-note 0 0 0 0 Nothing found",
        "\nsearch-below 0 0 0 0 Searched: Claude Code, Codex, Pi, OpenCode, Antigravity, and the chats you had here in the last 30 days.",
        "\nsearch-below 0 0 0 0 What was said to Gemini CLI in a Terminal is not searched.\n",
    ));
    maybe_save_frame(&mut app, &host.0, "nothing-found");
    // The same words among everything.
    app.click("search-tab everything");
    see(&mut app, "\nsearch everything ");
    see(&mut app, "\nsearch-below 0 0 0 0 What was said to Gemini CLI in a Terminal is not searched.\n");
    drop(app);
    let pair = Pair::earlier("0.37");
    talked(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 860");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("command 83");
    see(&mut app, "\nsearch conversations ");
    until(|| app.picks().iter().any(|row| row.contains("Flaky bridge test")));
    app.ask("commit fail");
    until(|| app.picks().iter().any(|row| row.trim_start_matches('*').starts_with("Why does the retry fail at night? | You · Flaky bridge test")));
    // As a sign with its reason, where the system's letters leave the words
    // no room.
    until(|| app.scene().lines().any(|line| line.starts_with("search-reading ") && (line.ends_with(" Not all searched") || line.ends_with(" sign Update Moonship on studio to search Pi and OpenCode there too."))));
    app.ask("commit  at a thundering herd");
    see(&mut app, "\nsearch-note 0 0 0 0 Nothing found\nsearch-below 0 0 0 0 Update Moonship on studio to search Pi and OpenCode there too.\n");
}

/// A computer that comes to none of its conversations while it is asked, as
/// one of before with a slow disk may, is asked once more; then it is said
/// how far it came, and never that nothing was found.
#[test]
fn a_computer_that_reads_none_of_its_conversations_is_asked_again_and_nothing_is_not_said_to_be_found() {
    let there = Client::new();
    let asked = there.0.join("asked");
    let none = format!(
        r#" | /usr/bin/perl -e 'binmode STDIN; binmode STDOUT; $| = 1; while (sysread(STDIN, my $told, 65536)) {{ if ($told =~ s/"read":\d,"of":/"read":0,"of":/) {{ open(my $asked, ">>", "{}"); print $asked "."; close($asked) }} print $told }}'"#,
        asked.display()
    );
    let pair = Pair::through_to(there, "", &none);
    talked(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 860");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("command 83");
    see(&mut app, "\nsearch conversations ");
    until(|| app.picks().iter().any(|row| row.contains("Flaky bridge test")));
    app.ask("commit thundering herd");
    see(&mut app, "\nsearch-note 0 0 0 0 Not all searched\nsearch-below 0 0 0 0 Searched 0 of 2 conversations on studio.\n");
    assert!(!app.scene().contains("Searched: "), "{}", app.scene());
    assert_eq!(fs::read_to_string(&asked).unwrap(), "..");
    maybe_save_frame(&mut app, &pair.here.0, "not-all-searched");
}
