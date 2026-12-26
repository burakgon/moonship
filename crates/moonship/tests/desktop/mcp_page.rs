//! The MCP Servers page in Settings: a computer's one list of MCP servers
//! for all its agents, on this computer and on another. Where a test needs
//! more than its own home can tell, a folder answers in the computer's
//! place, word by word.
use super::mcp_servers::browses_at;
use super::servers::can_look;
use super::*;
use crate::stand_ins::program;
use std::path::{Path, PathBuf};

pub(super) const EVERY: &str = include_str!("../data/mcp/every-state.json");
const FIRST: &str = include_str!("../data/mcp/first.json");
const FIRST_FOUND: &str = include_str!("../data/mcp/first-found.json");
const UNREADABLE: &str = include_str!("../data/mcp/unreadable.json");
const FILE: &str = include_str!("../data/mcp/mcp-servers");

const TAB: u16 = 0x30;
const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
const SPACE: u16 = 0x31;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;
const SHIFT: usize = 0x20000;

/// A folder that answers in the place of the window's computers.
pub(super) struct Answers(pub(super) PathBuf);

impl Answers {
    /// One that tells `list`, and the servers of the file beside it.
    pub(super) fn of(host: &Client, list: &str) -> Answers {
        let answers = Answers(host.0.join("answers"));
        std::fs::create_dir_all(&answers.0).unwrap();
        answers.say("list", list);
        private(&answers.0.join("mcp-servers"), FILE);
        answers
    }

    /// What `word` is answered from now on; nothing yet where that is empty.
    pub(super) fn say(&self, word: &str, text: &str) {
        let new = self.0.join("new");
        std::fs::write(&new, text).unwrap();
        std::fs::rename(new, self.0.join(format!("{word}.json"))).unwrap();
    }

    pub(super) fn asked(&self) -> String {
        std::fs::read_to_string(self.0.join("asked")).unwrap_or_default()
    }

    /// Waits until this was asked.
    #[track_caller]
    pub(super) fn was_asked(&self, words: &str) {
        let deadline = patience();
        while !self.asked().lines().any(|line| line == words) {
            assert!(std::time::Instant::now() < deadline, "{words:?} was never asked: {}", self.asked());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// A file only its owner reads, as the list is kept.
pub(super) fn private(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// The file of a computer's list as it is now.
pub(super) fn kept(host: &Client) -> String {
    std::fs::read_to_string(host.0.join("config/mcp-servers")).unwrap()
}

/// The same without what lays it out.
fn squeezed(host: &Client) -> String {
    kept(host).split_whitespace().collect()
}

/// The clipboard, from the form's field, which is cancelled after.
fn copy(app: &mut App, lines: &str) {
    app.click("mcp-button add");
    see(app, " form\n");
    app.ask(&format!("paste-lines {lines}"));
    app.ask("select-all");
    app.ask("copy");
    press(app, "cancel");
    until(|| !line(app, "mcp-sheet ").ends_with(" form"));
}

/// The list with `server` in it at another revision.
fn revised(list: &str, server: &str, revision: u32) -> String {
    let at = list.find(&format!("\"name\": \"{server}\"")).expect("the server");
    let from = at + list[at..].find("\"revision\": ").expect("its revision") + "\"revision\": ".len();
    let to = from + list[from..].find(',').expect("what follows");
    format!("{}{revision}{}", &list[..from], &list[to..])
}

pub(super) fn window(host: &Client) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1200 800");
    app.ask("focus in");
    app
}

/// Claude Code and Pi on a computer.
pub(super) fn agents(host: &Client) {
    let bin = host.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    for agent in ["claude", "pi"] {
        program(&bin.join(agent), "#!/bin/sh\nexec cat\n");
    }
}

/// A window on a computer with Claude Code and Pi, on the page.
fn with_agents(host: &Client) -> App {
    agents(host);
    let mut app = window(host);
    app.ask("settings mcp-servers");
    see(&mut app, "\nmcp-sheet ");
    app
}

/// A window whose computers answer from that folder, on the page.
pub(super) fn page(app: &mut App, answers: &Answers) {
    app.ask(&format!("mcp-answers {}", answers.0.display()));
    app.ask("settings mcp-servers");
    see(app, "\nmcp-sheet ");
}

/// Another section, and back.
fn to_another_section_and_back(app: &mut App) {
    app.ask("settings agents");
    see(app, "\nagents page ");
    app.ask("settings mcp-servers");
    see(app, "\nmcp-sheet ");
}

/// Another size of the window, once the page stands in it.
fn resize(app: &mut App, width: u32, height: u32) {
    app.ask(&format!("resize {width} {height}"));
    until(|| {
        let (page, card) = (place(&line(app, "mcp-sheet ")), place(&line(app, "setting card ")));
        // To a pixel, which its edge has.
        let ends = |r: [i32; 4]| [r[0] + r[2], r[1] + r[3]];
        card[2] <= 2 * width as i32 && ends(page).iter().zip(ends(card)).all(|(page, card)| (page - card).abs() <= 4)
    });
}

pub(super) fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

/// The first four numbers of a line: where that is.
fn place(line: &str) -> [i32; 4] {
    let words: Vec<&str> = line.split(' ').collect();
    let at = (0..words.len().saturating_sub(3)).find(|&at| words[at..at + 4].iter().all(|word| word.parse::<i32>().is_ok())).unwrap_or_else(|| panic!("no place in {line:?}"));
    std::array::from_fn(|i| words[at + i].parse().unwrap())
}

/// All the page says, its lines one after another.
fn said(app: &mut App) -> String {
    let scene = app.scene();
    let words = scene.lines().filter_map(|line| line.strip_prefix("mcp-says ")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned());
    words.collect::<Vec<_>>().join(" ")
}

/// Waits until the page says so.
#[track_caller]
pub(super) fn says(app: &mut App, words: &str) {
    let deadline = patience();
    while !said(app).contains(words) {
        assert!(std::time::Instant::now() < deadline, "{words:?} is not in {}", said(app));
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Waits until the line that begins so ends so.
#[track_caller]
pub(super) fn reads(app: &mut App, start: &str, end: &str) {
    let deadline = patience();
    while !line(app, start).ends_with(end) {
        assert!(std::time::Instant::now() < deadline, "{start}… never ends with {end:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Brings what the page calls `spot` into sight, with the wheel over its
/// column.
#[track_caller]
fn bring(app: &mut App, spot: &str) {
    let start = format!("mcp-button {spot} ");
    see(app, &format!("\n{start}"));
    for _ in 0..60 {
        let at = line(app, &start);
        if !at.ends_with(" hidden") {
            return;
        }
        let ([x, y, ..], [left, top, width, high]) = (place(&at), place(&line(app, "mcp-sheet ")));
        // The list's rows, or the page's own edge, where no field is.
        let over = if ["row-", "found-", "take-"].iter().any(|kind| spot.starts_with(kind)) { x + 4 } else { left + width - 8 };
        let middle = top + high * 2 / 3;
        app.ask(&format!("wheel {over} {middle} {}", if y > middle { -1 } else { 1 }));
    }
    panic!("{spot} never comes into sight: {}", app.scene());
}

#[track_caller]
pub(super) fn press(app: &mut App, spot: &str) {
    bring(app, spot);
    app.click(&format!("mcp-button {spot}"));
}

/// Writes `text` in the place of what a field says.
#[track_caller]
pub(super) fn write(app: &mut App, field: &str, text: &str) {
    press(app, field);
    app.ask("select-all");
    app.ask(&format!("commit {text}"));
}

/// What a server's page gives, pasted, stands under it in its parts to be
/// looked at; Return makes a server of it that every agent has, and its key
/// is on the page no more.
#[test]
fn a_pasted_line_and_return_make_a_server_for_every_agent() {
    let host = Client::new();
    let mut app = with_agents(&host);
    says(&mut app, "No MCP servers yet Write a server once, and every agent on this");
    app.click("mcp-button first-add");
    see(&mut app, " form\n");
    app.ask("paste claude mcp add notes -e NOTES_TOKEN=made-up-secret-0001 -- /nowhere/notes-server --stdio");
    reads(&mut app, "mcp-field name ", " | notes");
    reads(&mut app, "mcp-field command ", " | /nowhere/notes-server --stdio");
    reads(&mut app, "mcp-field value-name-0 ", " | NOTES_TOKEN");
    assert!(line(&mut app, "mcp-field value-0 ").contains(" dotted"), "{}", app.scene());
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nmcp-button row-notes ");
    see(&mut app, " chosen=row-notes\n");
    for agent in ["claude", "pi"] {
        reads(&mut app, &format!("mcp-switch {agent} "), " on");
    }
    reads(&mut app, "mcp-field command ", " | /nowhere/notes-server --stdio");
    assert!(!app.scene().contains("made-up-secret"), "{}", app.scene());
    let list = host.ok(&["mcp", "list"]);
    assert!(list.starts_with("notes\t") && list.contains("\tEvery agent\t"), "{list}");
}

/// A server that came is started once, to see its tools. One that does not
/// start says why, and is started again as what it runs changes.
#[test]
fn a_server_that_came_is_started_once_and_says_its_tools() {
    let host = Client::new();
    let serve = host.0.join("notes-server");
    std::fs::write(host.0.join("server.pl"), include_str!("../../src/mcp_list/client/server.pl")).unwrap();
    program(&serve, &format!("#!/bin/sh\nexec perl '{0}/server.pl' new '{0}/asked'\n", host.0.display()));
    let mut app = with_agents(&host);
    says(&mut app, "No MCP servers yet");
    app.click("mcp-button first-add");
    see(&mut app, " form\n");
    app.ask(&format!("paste {}", serve.display()));
    reads(&mut app, "mcp-field name ", " | notes");
    send_key(&mut app, RETURN, 0);
    see(&mut app, " chosen=row-notes\n");
    says(&mut app, "Works · 3 tools");
    press(&mut app, "tools");
    says(&mut app, "Finds things.");
    let begun = || std::fs::read_to_string(host.0.join("asked")).unwrap().lines().filter(|line| line.starts_with("pid ")).count();
    assert_eq!(begun(), 1);
    write(&mut app, "command", "/nowhere/notes-server");
    send_key(&mut app, RETURN, 0);
    says(&mut app, if cfg!(target_os = "macos") { "notes-server is not on this Mac." } else { "notes-server is not on this computer." });
    assert_eq!(begun(), 1);
}

/// A server that came asks once for the agents that read only a list of
/// their own, naming each file and what stands in it. Nothing is written
/// before Add; Don't Add is kept, and Esc says nothing.
#[test]
fn the_card_names_every_file() {
    let host = Client::new();
    let nobody_asked = EVERY.replace(r#""own": "yes""#, r#""own": """#);
    let answers = Answers::of(&host, &nobody_asked);
    let mut app = window(&host);
    page(&mut app, &answers);
    app.click("mcp-button add");
    see(&mut app, " form\n");
    answers.say("add", &nobody_asked.replace(r#""added": []"#, r#""added": ["tracker"]"#));
    answers.say("allow", EVERY);
    app.ask("paste https://files.example.com/mcp");
    send_key(&mut app, RETURN, 0);
    see(&mut app, " Add tracker to Codex's and Antigravity's own lists?\n");
    for file in ["~/.codex/config.toml", "~/.gemini/config/mcp_config.json"] {
        assert!(app.scene().contains(&format!("\nmcp-own-file {file}\n")), "{}", app.scene());
    }
    for note in ["Antigravity's file holds the headers as they are. Only you can read it.", "Codex's file holds the address with its key. Only you can read it."] {
        assert!(app.scene().contains(note), "{}", app.scene());
    }
    // It came by itself: a Return on its way to the form answers nothing.
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nmcp-own add ");
    assert!(!answers.asked().contains(" allow "), "{}", answers.asked());
    app.click("mcp-own add");
    answers.was_asked("local allow codex yes tracker");
    answers.was_asked("local allow agy yes tracker");
    // A switch of such an agent asks for that agent alone.
    press(&mut app, "row-github");
    see(&mut app, " chosen=row-github\n");
    press(&mut app, "use-agy");
    see(&mut app, " Add github to Antigravity's own list?\n");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nmcp-own "));
    press(&mut app, "use-agy");
    see(&mut app, "\nmcp-own dont-add ");
    assert!(!answers.asked().contains(" allow agy no "), "Esc is no answer: {}", answers.asked());
    app.click("mcp-own dont-add");
    answers.was_asked("local allow agy no github");
}

/// Codex, which changes its own list as the real one does, and Antigravity,
/// beside Claude Code and Pi: each with the file of its own that is given.
fn with_lists(host: &Client, claudes: &str, codexs: &str, antigravitys: &str) {
    agents(host);
    program(&host.0.join(".local/bin/codex"), include_str!("../mcp_list/codex.pl"));
    program(&host.0.join(".local/bin/agy"), "#!/bin/sh\nexec cat\n");
    for (file, text) in [(CLAUDES, claudes), (CODEXS, codexs), (ANTIGRAVITYS, antigravitys)] {
        private(&host.0.join(file), text);
    }
}

const CLAUDES: &str = ".claude.json";
const CODEXS: &str = ".codex/config.toml";
const ANTIGRAVITYS: &str = ".gemini/config/mcp_config.json";

/// What the agents have in lists of their own is offered, what two have alike
/// once. All of it comes by one press, one of each name and address, and
/// stays where it was. An agent keeps its own; one that reads only a list of
/// its own is asked about, and has the others from then on.
#[test]
fn what_the_agents_have_comes_by_a_press_and_stays_theirs() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let claudes = r#"{"numStartups": 3, "mcpServers": {"files": {"command": "made-up-files", "args": ["--folder", "~/Documents"], "env": {"FILES_KEY": "made-up-key"}}, "tracker": {"type": "http", "url": "https://tracker.example/mcp"}, "events": {"type": "sse", "url": "https://events.example/sse"}}}"#;
    let codexs = "model = \"gpt-6\" # the big one\n\n[mcp_servers.files]\ncommand = \"made-up-files\"\nargs = [\"--folder\", \"~/Documents\"]\nenv = { FILES_KEY = \"made-up-key\" }\n\n[mcp_servers.tracker_of_work]\nurl = \"https://tracker.example/mcp/\"\n\n[mcp_servers.Search]\ncommand = \"made-up-search\"\n";
    let antigravitys = r#"{"mcpServers": {"search": {"command": "other-search"}}}"#;
    with_lists(&host, claudes, codexs, antigravitys);
    let read = |file: &str| std::fs::read_to_string(host.0.join(file)).unwrap();
    let mut app = window(&host);
    app.ask("settings mcp-servers");
    see(&mut app, "\nmcp-sheet ");
    says(&mut app, "Claude Code, Codex and Antigravity have 6 of their own. Add 4 of them here, and every agent on this");
    for row in ["claude-events", "claude-files", "codex-Search", "agy-search", "claude-tracker", "codex-tracker_of_work"] {
        assert!(app.scene().contains(&format!("\nmcp-row found-{row} ")), "{row}: {}", app.scene());
    }
    assert!(app.scene().contains(" | files | In Claude Code and Codex"), "{}", app.scene());
    app.click("mcp-button take-all");
    // Codex has all of these itself, so it is asked about nothing.
    see(&mut app, " Add 2 servers to Antigravity's own list?\n");
    assert!(app.scene().contains("Antigravity keeps its own search."), "{}", app.scene());
    assert_eq!((read(CLAUDES).as_str(), read(CODEXS).as_str(), read(ANTIGRAVITYS).as_str()), (claudes, codexs, antigravitys));
    let names = || (kept(&host).matches("\"name\": ").count(), ["files", "Search", "tracker"].iter().all(|name| kept(&host).contains(&format!("\"name\": \"{name}\""))));
    assert_eq!(names(), (3, true), "{}", kept(&host));
    app.click("mcp-own add");
    until(|| read(ANTIGRAVITYS).contains("\"tracker\"") && read(ANTIGRAVITYS).contains("\"files\""));
    assert!(read(ANTIGRAVITYS).contains(r#""search": {"command": "other-search"}"#), "{}", read(ANTIGRAVITYS));
    see(&mut app, " chosen=row-files\n");
    says(&mut app, "Claude Code Uses its own “files” Codex Uses its own “files” Pi Antigravity In its own list, so also outside Moonship");
    says(&mut app, "made-up-files is not on this ");
    assert_eq!((read(CLAUDES).as_str(), read(CODEXS).as_str()), (claudes, codexs));
    // One that is removed is only its agents' again, and goes from the list
    // it was put into.
    press(&mut app, "remove");
    see(&mut app, "\nmcp-remove remove ");
    app.click("mcp-remove remove");
    see(&mut app, "\nmcp-row found-claude-files ");
    assert!(!read(ANTIGRAVITYS).contains("\"files\""), "{}", read(ANTIGRAVITYS));
    // Where that cannot be, the page says so until it can.
    let file = host.0.join(ANTIGRAVITYS);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o400)).unwrap();
    press(&mut app, "row-tracker");
    see(&mut app, " chosen=row-tracker\n");
    press(&mut app, "remove");
    see(&mut app, "\nmcp-remove remove ");
    app.click("mcp-remove remove");
    says(&mut app, "tracker is out of your list, but still in ~/.gemini/config/mcp_config.json: Moonship may not write to it.");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    app.ask("focus out");
    app.ask("focus in");
    until(|| !said(&mut app).contains("is out of your list"));
    assert!(!read(ANTIGRAVITYS).contains("tracker") && read(ANTIGRAVITYS).contains("other-search"), "{}", read(ANTIGRAVITYS));
}

/// Codex changes its list itself once a person said yes, and its switch takes
/// the entry out again. A list that cannot be changed is said beside the
/// switch, on or off, with the line that does it by hand.
#[test]
fn codexs_own_list_follows_its_switch() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let mine = "# By hand\nmodel = \"gpt-6\" # the big one\n";
    with_lists(&host, "{}", mine, "{}");
    std::fs::remove_file(host.0.join(".local/bin/agy")).unwrap();
    let file = host.0.join(CODEXS);
    let read = || std::fs::read_to_string(&file).unwrap();
    let may = |mode: u32| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
    let mut app = window(&host);
    app.ask("settings mcp-servers");
    see(&mut app, "\nmcp-button first-add ");
    app.click("mcp-button first-add");
    see(&mut app, " form\n");
    app.ask("paste https://files.example/mcp");
    send_key(&mut app, RETURN, 0);
    see(&mut app, " Add files to Codex's own list?\n");
    assert!(app.scene().contains("\nmcp-own-file ~/.codex/config.toml\n"), "{}", app.scene());
    assert_eq!(read(), mine);
    app.click("mcp-own add");
    says(&mut app, "In its own list, so also outside Moonship");
    let with = format!("{mine}\n[mcp_servers.files]\nurl = \"https://files.example/mcp\"\n");
    assert_eq!(read(), with);
    press(&mut app, "use-codex");
    until(|| read() == mine);
    until(|| line(&mut app, "mcp-switch codex ").ends_with(" off") && !said(&mut app).contains("outside Moonship"));
    may(0o400);
    press(&mut app, "use-codex");
    says(&mut app, "Its list could not be changed: Moonship may not write to it.");
    press(&mut app, "copy-codex");
    see(&mut app, " Copied");
    assert!(line(&mut app, "mcp-switch codex ").ends_with(" on"), "{}", app.scene());
    // On again it is there; turned off where that cannot be, Codex has it
    // still, and the page does not leave it at the switch.
    may(0o600);
    app.ask("focus out");
    app.ask("focus in");
    until(|| read() == with);
    says(&mut app, "In its own list, so also outside Moonship");
    may(0o400);
    press(&mut app, "use-codex");
    says(&mut app, "Its list could not be changed: Moonship may not write to it.");
    assert!(line(&mut app, "mcp-switch codex ").ends_with(" off") && !app.scene().contains("\nmcp-button copy-codex "), "{}", app.scene());
    assert_eq!(read(), with);
    may(0o600);
}

/// Dots stand for a key till its eye is pressed, and stand there again once
/// the page was left.
#[test]
fn a_value_is_dotted_until_its_eye_is_pressed() {
    let host = Client::new();
    private(&host.0.join("config/mcp-servers"), FILE);
    let mut app = with_agents(&host);
    press(&mut app, "row-search");
    reads(&mut app, "mcp-field value-name-0 ", " | SEARCH_API_KEY");
    let dotted = |app: &mut App| line(app, "mcp-field value-0 ").contains(" dotted") && !app.scene().contains("sk-made-up-0001");
    assert!(dotted(&mut app), "{}", app.scene());
    press(&mut app, "eye-0");
    reads(&mut app, "mcp-field value-0 ", " | sk-made-up-0001");
    press(&mut app, "eye-0");
    until(|| dotted(&mut app));
    press(&mut app, "eye-0");
    reads(&mut app, "mcp-field value-0 ", " | sk-made-up-0001");
    to_another_section_and_back(&mut app);
    see(&mut app, "\nmcp-field value-0 ");
    assert!(dotted(&mut app), "{}", app.scene());
}

/// A value of several lines does not lose all but the first as it is pasted:
/// JSON is written in one, and anything else stays out, with why.
#[test]
fn a_pasted_value_goes_in_whole_or_says_why_not() {
    let host = Client::new();
    private(&host.0.join("config/mcp-servers"), FILE);
    let mut app = with_agents(&host);
    press(&mut app, "row-search");
    press(&mut app, "eye-0");
    reads(&mut app, "mcp-field value-0 ", " | sk-made-up-0001");
    press(&mut app, "value-0");
    app.ask("select-all");
    app.ask(r"paste-lines -----BEGIN KEY-----\nMIIE\n-----END KEY-----");
    says(&mut app, "A value is one line, and what you pasted has several.");
    reads(&mut app, "mcp-field value-0 ", " | sk-made-up-0001");
    app.ask(r#"paste-lines {\n  "on": [1, 2],\n  "key": "a  b"\n}\n"#);
    reads(&mut app, "mcp-field value-0 ", r#" | {"on":[1,2],"key":"a  b"}"#);
    assert!(!said(&mut app).contains("has several"), "{}", app.scene());
    send_key(&mut app, RETURN, 0);
    until(|| kept(&host).contains(r#"{\"on\":[1,2],\"key\":\"a  b\"}"#));
}

/// So does a key that is a word of the command or a part of the address, in
/// the form as on the page. Where it is written it stands as it is, and so it
/// is copied.
#[test]
fn a_key_in_a_command_or_an_address_is_dotted_too() {
    const WHOLE: &str = "/nowhere/notes-server --api-key made-up-secret-0003";
    const DOTTED: &str = " | /nowhere/notes-server --api-key ••••••••";
    let host = Client::new();
    private(&host.0.join("config/mcp-servers"), FILE);
    let mut app = with_agents(&host);
    app.click("mcp-button add");
    see(&mut app, " form\n");
    app.ask(&format!("paste {WHOLE}"));
    reads(&mut app, "mcp-field command ", DOTTED);
    press(&mut app, "eye-command");
    reads(&mut app, "mcp-field command ", &format!(" | {WHOLE}"));
    // Put away the form keeps what was typed, but does not show the key.
    app.click("mcp-button row-github");
    app.click("mcp-button add");
    see(&mut app, " form\n");
    reads(&mut app, "mcp-field command ", DOTTED);
    press(&mut app, "save");
    see(&mut app, " chosen=row-notes\n");
    reads(&mut app, "mcp-field command ", DOTTED);
    assert!(!app.scene().contains("made-up-secret"), "{}", app.scene());
    press(&mut app, "command");
    reads(&mut app, "mcp-field command ", &format!(" | {WHOLE}"));
    app.ask("select-all");
    assert!(app.ask("copy").contains(WHOLE));
    // The keys go on to its eye, which they open.
    send_key(&mut app, TAB, 0);
    reads(&mut app, "mcp-field command ", DOTTED);
    send_key(&mut app, SPACE, 0);
    reads(&mut app, "mcp-field command ", &format!(" | {WHOLE}"));
    to_another_section_and_back(&mut app);
    see(&mut app, "\nmcp-field command ");
    reads(&mut app, "mcp-field command ", DOTTED);
    // Written anew it is kept as it is written, not as it shows.
    press(&mut app, "command");
    app.ask("select-all");
    app.ask("commit /nowhere/notes-server --quiet --api-key made-up-secret-0004");
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nmcp-saved ");
    assert!(kept(&host).contains("made-up-secret-0004") && !kept(&host).contains("made-up-secret-0003"), "{}", kept(&host));
    press(&mut app, "row-tracker");
    reads(&mut app, "mcp-field address ", " dotted | https://tracker.example.com/mcp?key=••••••••");
    assert!(!app.scene().contains("made-up-0002"), "{}", app.scene());
    press(&mut app, "eye-address");
    reads(&mut app, "mcp-field address ", " | https://tracker.example.com/mcp?key=made-up-0002");
}

/// What is written in the form waits there while it is put away, while
/// another section shows and while Settings is closed; Cancel lets go of it.
#[test]
fn what_was_typed_waits_in_the_form() {
    let host = Client::new();
    let mut app = with_agents(&host);
    says(&mut app, "No MCP servers yet");
    app.click("mcp-button first-add");
    see(&mut app, " form\n");
    app.ask("commit npx -y notes-server");
    reads(&mut app, "mcp-field name ", " | notes");
    write(&mut app, "name", "my-notes");
    let waits = |app: &mut App| {
        app.click("mcp-button add");
        reads(app, "mcp-paste ", " | \"npx -y notes-server\"");
        reads(app, "mcp-field name ", " | my-notes");
    };
    send_key(&mut app, ESCAPE, 0);
    says(&mut app, "No MCP servers yet");
    waits(&mut app);
    to_another_section_and_back(&mut app);
    says(&mut app, "No MCP servers yet");
    waits(&mut app);
    send_key(&mut app, ESCAPE, 0);
    says(&mut app, "No MCP servers yet");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nmcp-sheet "));
    app.ask("settings mcp-servers");
    says(&mut app, "No MCP servers yet");
    waits(&mut app);
    press(&mut app, "cancel");
    says(&mut app, "No MCP servers yet");
    app.click("mcp-button add");
    reads(&mut app, "mcp-paste ", " | \"\"");
    assert!(host.ok(&["mcp", "list"]).starts_with("No MCP servers yet."));
}

/// The lines of a .env file, from the clipboard or pasted into a name, are
/// shown first and go in as one change, after which the server is tried once.
/// One that no list takes stays with why, and holds none of the others back.
#[test]
fn lines_of_an_env_file_are_one_change_and_one_try() {
    let host = Client::new();
    let answers = Answers::of(&host, EVERY);
    answers.say("try", "");
    answers.say("set", "");
    let mut app = window(&host);
    page(&mut app, &answers);
    copy(&mut app, "# time\\nREGION=eu\\nexport TIME_KEY='a b'\\nREGION=us");
    press(&mut app, "row-new");
    super::dropping::clipboard_waits(&mut app);
    press(&mut app, "paste-env");
    super::dropping::clipboard_answers(&mut app);
    says(&mut app, "Found 2 variables on the clipboard: TIME_KEY, REGION.");
    assert!(!answers.asked().contains(" set "), "{}", answers.asked());
    press(&mut app, "paste-add");
    answers.was_asked(r#"local set new 1 {"variables":{"TIME_KEY":"a b","REGION":"us"}}"#);
    answers.say("set", &revised(EVERY, "new", 2));
    answers.was_asked("local try new");
    // Into a name, with one that is none.
    answers.say("set", "");
    press(&mut app, "add-value");
    app.ask("paste-lines NEXT=1\\nno name=2\\nLAST=3");
    until(|| answers.asked().lines().any(|line| line.starts_with("local set new ") && line.ends_with(r#" {"variables":{"NEXT":"1","LAST":"3"}}"#)));
    says(&mut app, "\"no name\" is not a name");
    let scene = app.scene();
    for (at, name) in ["NEXT", "no name", "LAST"].iter().enumerate() {
        assert!(scene.lines().any(|line| line.starts_with(&format!("mcp-field value-name-{at} ")) && line.ends_with(&format!(" | {name}"))), "{name}: {scene}");
    }
    assert_eq!(answers.asked().lines().filter(|line| line.starts_with("local try ")).count(), 1, "{}", answers.asked());
}

/// What is changed while a change before it is on its way goes on from that
/// one: it was refused as changed elsewhere. The server is tried once the
/// last of them is kept.
#[test]
fn changes_after_each_other_are_all_kept() {
    let host = Client::new();
    let answers = Answers::of(&host, EVERY);
    answers.say("try", "");
    answers.say("set", "");
    let mut app = window(&host);
    page(&mut app, &answers);
    press(&mut app, "row-new");
    see(&mut app, "\nmcp-field command ");
    write(&mut app, "command", "uvx mcp-server-time --utc");
    send_key(&mut app, RETURN, 0);
    answers.was_asked(r#"local set new 1 {"command":["uvx","mcp-server-time","--utc"]}"#);
    write(&mut app, "name", "clock");
    send_key(&mut app, RETURN, 0);
    press(&mut app, "add-value");
    app.ask("commit REGION");
    send_key(&mut app, RETURN, 0);
    app.ask("commit eu");
    send_key(&mut app, RETURN, 0);
    assert_eq!(answers.asked().lines().filter(|line| line.contains(" set ")).count(), 1, "{}", answers.asked());
    let (second, third) = (revised(EVERY, "new", 2), revised(EVERY, "new", 3).replace(r#""name": "new""#, r#""name": "clock""#));
    answers.say("set", &second);
    answers.was_asked(r#"local set new 2 {"name":"clock"}"#);
    answers.say("set", &third);
    until(|| answers.asked().lines().any(|line| line.starts_with("local set clock ") && line.ends_with(r#" {"variables":{"REGION":"eu"}}"#)));
    answers.was_asked("local try clock");
    let asked = answers.asked();
    assert_eq!(asked.lines().filter(|line| line.contains(" try ")).count(), 1, "{asked}");
    assert!(asked.find(" try ") > asked.rfind(" set "), "{asked}");
}

/// Every button is there and whole at every width, brought into sight where
/// it is not, and Add a Server… goes into the head's menu where the head has
/// no room for it.
#[test]
fn a_narrow_window_keeps_every_button() {
    let host = Client::new();
    let answers = Answers::of(&host, EVERY);
    let mut app = window(&host);
    page(&mut app, &answers);
    for (width, height) in [(1600, 1000), (640, 600), (480, 600)] {
        resize(&mut app, width, height);
        for name in ["github", "linear", "memory", "search"] {
            press(&mut app, &format!("row-{name}"));
            see(&mut app, &format!(" chosen=row-{name}\n"));
            see(&mut app, "\nmcp-field name ");
            let sheet = place(&line(&mut app, "mcp-sheet "));
            // Pressed where the edge of the list cuts it, it comes whole
            // into sight.
            let [_, y, _, high] = place(&line(&mut app, &format!("mcp-button row-{name} ")));
            assert!(y >= sheet[1] && y + high <= sheet[1] + sheet[3], "{width}: {name} stands cut at {y}, {high} high, in {sheet:?}");
            let spots: Vec<String> = app.scene().lines().filter_map(|line| line.strip_prefix("mcp-button ")?.split(' ').next().map(str::to_owned)).collect();
            for wanted in ["try", "remove", "use-claude", "name", "command", "add-value"].iter().filter(|wanted| !(name == "memory" && **wanted == "use-claude" || name == "linear" && **wanted == "command")) {
                assert!(spots.iter().any(|spot| spot == wanted), "{width}: {name} has no {wanted}: {spots:?}");
            }
            for spot in spots {
                bring(&mut app, &spot);
                let [x, _, w, _] = place(&line(&mut app, &format!("mcp-button {spot} ")));
                assert!(x >= sheet[0] && x + w <= sheet[0] + sheet[2], "{width}: {spot} of {name} leaves the page: {x} and {w} in {sheet:?}");
            }
        }
    }
    assert!(line(&mut app, "mcp-button page-more ").is_empty());
    resize(&mut app, 160, 600);
    assert!(line(&mut app, "mcp-button add ").is_empty());
    app.click("mcp-button page-more");
    app.ask("context-choose Add a Server…");
    see(&mut app, " form\n");
    resize(&mut app, 480, 600);
    for spot in ["cancel", "paste"] {
        assert!(!line(&mut app, &format!("mcp-button {spot} ")).ends_with(" hidden"), "{}", app.scene());
    }
}

/// A computer whose Moonship has no such list yet says what to do, and
/// nothing can be added there.
#[test]
fn an_older_computer_says_what_to_do() {
    // The first is of before a computer's profiles were asked for, and would
    // end the talk at such words; the other says it does not know them.
    for version in ["0.24", "0.37"] {
        let pair = Pair::earlier(version);
        let mut app = window(&pair.here);
        app.ask("settings mcp-servers");
        // It answers a moment after the window opened: its tab comes then.
        see(&mut app, "\nmcp-computer 1 studio\n");
        app.click("mcp-button tab-1");
        says(&mut app, "Update Moonship on studio to set up its MCP servers here.");
        app.click("mcp-button tab-0");
        says(&mut app, "No MCP servers yet");
    }
}

/// The same page of another computer: its own list, read and changed there.
#[test]
fn another_computers_list_is_kept_there() {
    let pair = Pair::new();
    private(&pair.there.0.join("config/mcp-servers"), FILE);
    let mut app = window(&pair.here);
    app.ask("settings mcp-servers");
    see(&mut app, "\nmcp-computer 1 studio");
    app.click("mcp-button tab-1");
    press(&mut app, "row-memory");
    says(&mut app, "Kept on studio, in a file only you can read.");
    see(&mut app, "\nmcp-field command ");
    write(&mut app, "command", "/opt/tools/memory-server --quiet");
    send_key(&mut app, RETURN, 0);
    // Its mark stands for two seconds, and may be gone before it is looked
    // for: what counts is what that computer keeps.
    until(|| app.scene().contains("\nmcp-saved ") || kept(&pair.there).contains("--quiet"));
    let there = kept(&pair.there);
    assert!(there.contains("--quiet"), "{there}");
    assert!(pair.here.ok(&["mcp", "list"]).starts_with("No MCP servers yet."));
}

/// What stands in an agent's own list is only read: it is started once it
/// was added to the list, not before.
#[test]
fn a_found_server_is_never_started() {
    let host = Client::new();
    let answers = Answers::of(&host, EVERY);
    answers.say("try", "");
    let mut app = window(&host);
    page(&mut app, &answers);
    press(&mut app, "found-claude-browser");
    see(&mut app, " chosen=found-claude-browser\n");
    says(&mut app, "npx chrome-devtools-mcp@latest It stays as it is in Claude Code and Cursor.");
    press(&mut app, "found-claude-jira");
    says(&mut app, "Cannot be added: its headers come from a command, and not every agent takes them from one.");
    assert!(!app.scene().contains("\nmcp-button take-claude-jira "));
    press(&mut app, "found-claude-browser");
    assert!(!answers.asked().contains(" try "), "{}", answers.asked());
    answers.say("take", &EVERY.replace(r#""name": "new""#, r#""name": "browser""#).replace(r#""added": []"#, r#""added": ["browser"]"#));
    app.click("mcp-button take-claude-browser");
    answers.was_asked("local take claude browser");
    see(&mut app, " chosen=row-browser\n");
    answers.was_asked("local try browser");
    says(&mut app, "Trying…");
}

/// The keys stay in the row they are in while an answer takes away another
/// one above it.
#[test]
fn the_keys_stay_in_their_row_as_another_goes() {
    let host = Client::new();
    let file = |variables: &str, revision: u32| format!(r#"{{"mcp":1,"servers":[{{"name":"search","command":["node","search.mjs"],"variables":{{{variables}}},"hidden":[],"off":[],"revision":{revision}}}],"own":{{}},"written":[]}}"#);
    let answers = Answers::of(&host, EVERY);
    private(&answers.0.join("mcp-servers"), &file(r#""ONE":"1","TWO":"2","THREE":"3""#, 1));
    let mut app = window(&host);
    page(&mut app, &answers);
    press(&mut app, "row-search");
    reads(&mut app, "mcp-field value-name-2 ", " | THREE");
    answers.say("set", "");
    press(&mut app, "cross-0");
    answers.was_asked(r#"local set search 1 {"variables":{"ONE":null}}"#);
    write(&mut app, "value-2", "three");
    private(&answers.0.join("mcp-servers"), &file(r#""TWO":"2","THREE":"3""#, 2));
    answers.say("list", &revised(EVERY, "search", 2));
    answers.say("set", &revised(EVERY, "search", 2));
    until(|| !app.scene().contains("\nmcp-field value-2 "));
    app.ask("commit  and more");
    reads(&mut app, "mcp-field value-1 ", " | three and more");
    reads(&mut app, "mcp-field value-0 ", " | 2");
    assert!(line(&mut app, "mcp-button value-1 ").contains(" focus"), "{}", app.scene());
    // What is kept is of the row it was typed in.
    send_key(&mut app, RETURN, 0);
    answers.was_asked(r#"local set search 2 {"variables":{"THREE":"three and more"}}"#);
}

/// Return keeps what a field says and says so; Esc takes back what was
/// typed; and a server that was changed elsewhere meanwhile is shown as it is
/// now, with what was typed still there.
#[test]
fn what_is_typed_is_kept_or_stays_with_why() {
    let host = Client::new();
    private(&host.0.join("config/mcp-servers"), FILE);
    let mut app = with_agents(&host);
    press(&mut app, "row-memory");
    reads(&mut app, "mcp-field command ", " | /opt/tools/memory-server");
    write(&mut app, "command", "/opt/tools/other");
    send_key(&mut app, ESCAPE, 0);
    reads(&mut app, "mcp-field command ", " | /opt/tools/memory-server");
    write(&mut app, "command", "/opt/tools/memory-server --quiet");
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nmcp-saved ");
    assert!(kept(&host).contains("--quiet"), "{}", kept(&host));
    // Another window, or a shell, changes it, once the page has read all it
    // asked for.
    says(&mut app, "memory-server is not on this ");
    host.ok(&["mcp", "remove", "memory"]);
    host.ok(&["mcp", "add", "--name", "memory", "--", "/opt/tools/newer"]);
    write(&mut app, "command", "/opt/tools/mine --quiet");
    send_key(&mut app, RETURN, 0);
    says(&mut app, "memory was changed elsewhere. This is how it is now.");
    reads(&mut app, "mcp-field command ", " | /opt/tools/mine --quiet");
    assert!(kept(&host).contains("/opt/tools/newer") && !kept(&host).contains("/opt/tools/mine"), "{}", kept(&host));
    // As it is now: Esc shows it, and Return changes that.
    press(&mut app, "command");
    send_key(&mut app, ESCAPE, 0);
    reads(&mut app, "mcp-field command ", " | /opt/tools/newer");
    write(&mut app, "command", "/opt/tools/mine --quiet");
    send_key(&mut app, RETURN, 0);
    until(|| kept(&host).contains("/opt/tools/mine"));
    says(&mut app, "mine is not on this ");
    // The window reads the list again as it comes to the front. What is
    // typed by then stays, with what became of it: leaving the field puts
    // it over the change of nobody, Return does.
    write(&mut app, "command", "/opt/tools/mine --loud");
    host.ok(&["mcp", "remove", "memory"]);
    host.ok(&["mcp", "add", "--name", "memory", "--", "/opt/tools/newest"]);
    app.ask("focus out");
    app.ask("focus in");
    says(&mut app, "memory was changed elsewhere. This is how it is now.");
    reads(&mut app, "mcp-field command ", " | /opt/tools/mine --loud");
    app.ask("commit er");
    says(&mut app, "memory was changed elsewhere. This is how it is now.");
    press(&mut app, "row-github");
    see(&mut app, " chosen=row-github\n");
    see(&mut app, "\nmcp-field value-0 ");
    press(&mut app, "row-memory");
    reads(&mut app, "mcp-field command ", " | /opt/tools/mine --louder");
    says(&mut app, "memory was changed elsewhere. This is how it is now.");
    assert!(kept(&host).contains("/opt/tools/newest") && !kept(&host).contains("--loud"), "{}", kept(&host));
    press(&mut app, "command");
    send_key(&mut app, RETURN, 0);
    until(|| kept(&host).contains("--louder"));
    says(&mut app, "mine is not on this ");
    // A name that is another's stays to be put right.
    write(&mut app, "name", "github");
    send_key(&mut app, RETURN, 0);
    says(&mut app, "There is a “github” in your list already.");
    reads(&mut app, "mcp-field name ", " | github");
    app.ask("select-all");
    app.ask("commit memories");
    send_key(&mut app, RETURN, 0);
    see(&mut app, " chosen=row-memories\n");
}

/// Asks the window to quit, which is answered by its end where nothing holds
/// it up.
fn quit(app: &mut App) {
    std::io::Write::write_all(app.child.stdin.as_mut().unwrap(), b"command 23\n").unwrap();
}

/// A server being written is this window's alone until it is added: a quit
/// asks first, with its form open and with another section in front.
#[test]
fn a_quit_asks_before_a_server_half_written_is_lost() {
    let host = Client::new();
    let mut app = with_agents(&host);
    says(&mut app, "No MCP servers yet");
    app.click("mcp-button first-add");
    see(&mut app, " form\n");
    app.ask("commit /nowhere/notes-server --stdio");
    reads(&mut app, "mcp-field name ", " | notes");
    for there in [true, false] {
        if !there {
            app.ask("settings agents");
            see(&mut app, "\nagents page ");
        }
        app.ask("command 23");
        see(&mut app, "An MCP server you did not add is lost.");
        app.click("quit stay");
        until(|| !app.scene().contains("\nquit "));
        assert!(!there || app.scene().contains(" form\n"), "the form stays as it was: {}", app.scene());
    }
    // It is there again, and once it is added there is nothing to ask about.
    app.ask("settings mcp-servers");
    see(&mut app, "\nmcp-sheet ");
    app.click("mcp-button first-add");
    reads(&mut app, "mcp-field name ", " | notes");
    press(&mut app, "save");
    see(&mut app, "\nmcp-button row-notes ");
    quit(&mut app);
    until(|| app.child.try_wait().unwrap().is_some());
    assert!(kept(&host).contains("/nowhere/notes-server"), "{}", kept(&host));
}

/// What stands typed in a field as Moonship quits is kept as leaving the field
/// keeps it, and what cannot be is asked about.
#[test]
fn what_is_typed_as_moonship_quits_is_kept_or_asked_about() {
    for _ in 0..3 {
        let host = Client::new();
        private(&host.0.join("config/mcp-servers"), FILE);
        let mut app = with_agents(&host);
        press(&mut app, "row-memory");
        reads(&mut app, "mcp-field command ", " | /opt/tools/memory-server");
        write(&mut app, "command", "/opt/tools/memory-server --quiet");
        reads(&mut app, "mcp-field command ", " | /opt/tools/memory-server --quiet");
        quit(&mut app);
        until(|| app.child.try_wait().unwrap().is_some());
        assert!(kept(&host).contains("--quiet"), "{}", kept(&host));
    }
    let host = Client::new();
    private(&host.0.join("config/mcp-servers"), FILE);
    let mut app = with_agents(&host);
    press(&mut app, "row-memory");
    reads(&mut app, "mcp-field name ", " | memory");
    write(&mut app, "name", "github");
    app.ask("command 23");
    see(&mut app, "A change to the MCP server memory that was not saved is lost.");
    app.click("quit stay");
    until(|| !app.scene().contains("\nquit "));
    // It stands there as it was typed, with why, and the keys in it.
    says(&mut app, "There is a “github” in your list already.");
    reads(&mut app, "mcp-field name ", " | github");
    // Also where another question stands there.
    press(&mut app, "remove");
    see(&mut app, "\nmcp-remove remove ");
    app.ask("command 23");
    see(&mut app, "A change to the MCP server memory that was not saved is lost.");
    assert!(!app.scene().contains("\nmcp-remove remove "), "{}", app.scene());
    app.click("quit stay");
    until(|| !app.scene().contains("\nquit "));
    write(&mut app, "name", "memories");
    quit(&mut app);
    until(|| app.child.try_wait().unwrap().is_some());
    assert!(kept(&host).contains(r#""name": "memories""#), "{}", kept(&host));
}

/// One that is still on its way as the window quits is waited for, and after
/// a while asked about.
#[test]
fn a_change_that_is_still_on_its_way_holds_a_quit_up() {
    let host = Client::new();
    let answers = Answers::of(&host, EVERY);
    answers.say("set", "");
    let mut app = window(&host);
    page(&mut app, &answers);
    press(&mut app, "row-new");
    see(&mut app, "\nmcp-field command ");
    write(&mut app, "command", "uvx mcp-server-time --utc");
    app.ask("command 23");
    see(&mut app, "A change to your MCP servers is still being saved.");
    answers.was_asked(r#"local set new 1 {"command":["uvx","mcp-server-time","--utc"]}"#);
    app.click("quit stay");
    until(|| !app.scene().contains("\nquit "));
    answers.say("set", &revised(EVERY, "new", 2));
    see(&mut app, "\nmcp-saved ");
    quit(&mut app);
    until(|| app.child.try_wait().unwrap().is_some());
}

/// A new variable whose value is pressed, or reached with Tab, before it has a
/// name: its row stays, and both are kept.
#[test]
fn a_new_variables_value_is_typed_before_its_name() {
    let host = Client::new();
    let answers = Answers::of(&host, EVERY);
    answers.say("set", "");
    let mut app = window(&host);
    page(&mut app, &answers);
    press(&mut app, "row-search");
    reads(&mut app, "mcp-field value-name-0 ", " | SEARCH_API_KEY");
    for by_tab in [false, true] {
        press(&mut app, "add-value");
        see(&mut app, "\nmcp-field value-name-1 ");
        if by_tab { send_key(&mut app, TAB, 0) } else { press(&mut app, "value-1") }
        app.ask("commit eu");
        reads(&mut app, "mcp-field value-1 ", " | eu");
        if !by_tab {
            press(&mut app, "cross-1");
            until(|| !app.scene().contains("\nmcp-field value-name-1 "));
        }
    }
    send_key(&mut app, TAB, SHIFT);
    app.ask("commit REGION");
    send_key(&mut app, RETURN, 0);
    answers.was_asked(r#"local set search 1 {"variables":{"REGION":"eu"}}"#);
}

/// An agent of several profiles asks which one signs in; the browser is
/// opened and waited for; and the address it ended on can be pasted, and
/// stays where it is not the one.
#[test]
fn a_sign_in_waits_for_the_browser_and_takes_its_address() {
    let host = Client::new();
    let answers = Answers::of(&host, EVERY);
    answers.say("signin", r#"{"version":1,"state":"waiting","url":"https://linear.example/authorize?state=made-up","port":0,"left":300,"why":""}"#);
    answers.say("signed", "");
    let mut app = window(&host);
    page(&mut app, &answers);
    press(&mut app, "row-linear");
    // Which profile: its menu stays inside the page at every width.
    for (width, height) in [(1600, 1000), (640, 700), (480, 700), (1200, 800)] {
        resize(&mut app, width, height);
        press(&mut app, "signin-claude");
        see(&mut app, "\nmenu shown ");
        let ([x, _, wide, _], sheet) = (place(&line(&mut app, "menu shown ")), place(&line(&mut app, "mcp-sheet ")));
        // To a pixel, which the edges of both have at the smallest width.
        assert!(x >= sheet[0] && x + wide <= sheet[0] + sheet[2] + 2, "{width}: the menu at {x}, {wide} wide, leaves {sheet:?}");
    }
    app.ask("context-choose Work");
    answers.was_asked("local signin linear claude claude@work");
    says(&mut app, "Waiting for your browser…");
    until(|| app.ask("links").contains("https://linear.example/authorize?state=made-up"));
    see(&mut app, "\nmcp-button cancel-claude ");
    // The browser takes long: where to paste its address.
    see(&mut app, "\nmcp-button back-claude ");
    says(&mut app, "If the browser ends on a page that does not open, paste its address here:");
    answers.say("finish", "no: That is not the address the browser ended on.");
    press(&mut app, "back-claude");
    app.ask("paste linear.example");
    send_key(&mut app, RETURN, 0);
    answers.was_asked("local finish linear claude claude@work linear.example");
    says(&mut app, "That is not the address the browser ended on.");
    answers.say("finish", r#"{"version":1,"state":"signed","url":"","port":0,"left":0,"why":""}"#);
    answers.say("list", &EVERY.replacen(r#""claude@work": false"#, r#""claude@work": true"#, 1));
    app.ask("select-all");
    app.ask("paste http://localhost:43123/callback?code=made-up");
    app.click("mcp-button finish-claude");
    says(&mut app, "Signed in on Work, not on Personal");
    assert!(!app.scene().contains("\nmcp-button back-claude "), "{}", app.scene());
}

/// Claude Code on a computer as it signs in to a server, with no service
/// behind it. It waits at the older of that computer's own two addresses and
/// has the browser come back to the newer one: that is free here, which a
/// test has on the same computer.
fn signs_in(host: &Client) {
    let mut script = include_str!("../../src/mcp_list/signing/agent.pl").to_owned();
    for (from, to) in [("localhost%3A", "%5B%3A%3A1%5D%3A"), ("my $home = $ENV{CLAUDE_CONFIG_DIR} ||", r#"mkdir "$ENV{HOME}/.claude"; my $home = $ENV{CLAUDE_CONFIG_DIR} || "$ENV{HOME}/.claude" ||"#)] {
        assert!(script.contains(from), "{from}");
        script = script.replace(from, to);
    }
    let bin = host.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    program(&bin.join("claude"), &script);
}

/// A sign-in to a server of another computer's list: the browser is here and
/// finds its way back to the agent that waits there, so nothing is pasted.
/// Where it cannot, the field for its address is there at once.
#[test]
fn a_sign_in_on_another_computer_ends_in_the_browser_here() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    signs_in(&pair.there);
    private(&pair.there.0.join("config/mcp-servers"), r#"{"mcp": 1, "servers": [{"name": "issues", "url": "https://mcp.issues.example/mcp", "headers": {}, "hidden": [], "off": [], "revision": 1, "tried": {"at": 1766560000, "state": "signin", "why": "", "said": "", "version": "", "tools": []}}]}"#);
    let mut app = window(&pair.here);
    app.ask("settings mcp-servers");
    see(&mut app, "\nmcp-computer 1 studio");
    app.click("mcp-button tab-1");
    press(&mut app, "row-issues");
    let since = std::time::Instant::now();
    press(&mut app, "signin-claude");
    until(|| app.ask("links").contains("https://login.example/authorize?"));
    says(&mut app, "Waiting for your browser…");
    // Only once that took ten seconds, as it may on a busy computer.
    let scene = app.scene();
    assert!(!scene.contains("\nmcp-button back-claude ") || since.elapsed() >= std::time::Duration::from_secs(10), "{scene}");
    let links = app.ask("links");
    let port = links.split("%3A%3A1%5D%3A").nth(1).and_then(|rest| rest.split('%').next()?.parse().ok()).unwrap_or_else(|| panic!("no port in {links}"));
    let read = browses_at("::1", port).expect("the way back of the sign-in");
    assert!(read.ends_with("Done"), "{read}");
    says(&mut app, "Works · 2 tools");
    says(&mut app, "Signed in");
    until(|| squeezed(&pair.there).contains(r#""signed":{"claude":true"#));
    // One whose page comes back to no port of that computer.
    let answers = Answers::of(&pair.here, EVERY);
    answers.say("list.studio", EVERY);
    answers.say("signin.studio", r#"{"version":1,"state":"waiting","url":"https://linear.example/authorize?state=made-up","port":0,"left":300,"why":""}"#);
    answers.say("signed.studio", "");
    page(&mut app, &answers);
    see(&mut app, "\nmcp-computer 1 studio");
    app.click("mcp-button tab-1");
    press(&mut app, "row-linear");
    press(&mut app, "signin-claude");
    app.ask("context-choose Work");
    // There with the first that says so, not after the ten seconds one has
    // that may still come back by itself.
    let waits = crate::patience::found(|| Some(app.scene()).filter(|scene| scene.contains("Waiting for your browser…"))).unwrap();
    assert!(waits.contains("\nmcp-button back-claude "), "{waits}");
}

/// From a chat's panel to a server, and to adding one. Closed, the page leaves
/// the chat in front as it was, with what was being written there.
#[test]
fn from_a_chat_to_the_page_and_back() {
    let host = Client::new();
    private(&host.0.join("config/mcp-servers"), super::mcp_servers::LIST);
    agents(&host);
    let (_, mut app) = super::telling::chat(&host, "pi", "Pi", r#"{"after":0,"state":{"can":["stop","queue"],"form":"chat"}}"#);
    app.ask("commit what I was writing");
    see(&mut app, " what I was writing");
    // It has its place once the chat was drawn.
    until(|| !line(&mut app, "talk-composer ").contains(" 0 0 0 0 "));
    let field = line(&mut app, "talk-composer ");
    app.ask("command 262");
    super::telling::says(&mut app, "mcp");
    app.click("parity-row-0");
    see(&mut app, " [Edit…]\n");
    app.click("parity-act-edit:github");
    see(&mut app, " chosen=row-github\n");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nsetting card "));
    assert_eq!(line(&mut app, "talk-composer "), field);
    app.click("parity-act-add");
    see(&mut app, " form\n");
    app.ask("commit npx -y half-a-line");
    // The form goes first, and is there again with what was written in it.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains(" form\n"));
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nsetting card "));
    assert_eq!(line(&mut app, "talk-composer "), field);
    app.click("parity-act-add");
    see(&mut app, " form\n");
    reads(&mut app, "mcp-paste ", " | \"npx -y half-a-line\"");
}

/// The page of an agent says which servers of the list it is given, and its
/// Edit… opens that list, where a switch changes what is said there.
#[test]
fn an_agents_page_says_its_servers_and_opens_the_list() {
    let host = Client::new();
    let server = |name: &str, off: &str| format!(r#"{{"name": "{name}", "command": ["{name}-mcp"], "variables": {{}}, "hidden": [], "off": [{off}], "revision": 1}}"#);
    private(&host.0.join("config/mcp-servers"), &format!(r#"{{"mcp": 1, "servers": [{}, {}]}}"#, server("github", ""), server("notes", r#""pi""#)));
    let mut app = with_agents(&host);
    app.ask("settings agents");
    see(&mut app, "\nagents-says local.claude | github and notes\n");
    app.click("agents-account local.pi");
    see(&mut app, "\nagents-says local.pi | github\n");
    app.click("button agents-servers local.pi");
    see(&mut app, "\nmcp-sheet ");
    press(&mut app, "row-github");
    press(&mut app, "use-pi");
    reads(&mut app, "mcp-switch pi ", " off");
    until(|| squeezed(&host).matches(r#""off":["pi"]"#).count() == 2);
    app.ask("settings agents");
    app.click("agents-account local.pi");
    see(&mut app, "\nagents-says local.pi | None\n");
}

/// Without the mouse: down the list, round what can be pressed, a switch
/// with Space, a field with Return, and out with Esc.
#[test]
fn everything_is_done_with_the_keys() {
    let host = Client::new();
    let answers = Answers::of(&host, EVERY);
    answers.say("use", "");
    let mut app = window(&host);
    page(&mut app, &answers);
    see(&mut app, " chosen=row-away\n");
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, UP, 0);
    see(&mut app, " chosen=row-github\n");
    see(&mut app, "\nmcp-field name ");
    let to = |app: &mut App, spot: &str, shift: usize| {
        for _ in 0..80 {
            send_key(app, TAB, shift);
            let at = line(app, &format!("mcp-button {spot} "));
            if at.contains(" focus") {
                assert!(!at.ends_with(" hidden"), "{spot} has the keys out of sight: {at}");
                return;
            }
        }
        panic!("Tab never comes to {spot}: {}", app.scene());
    };
    to(&mut app, "use-pi", 0);
    send_key(&mut app, SPACE, 0);
    answers.was_asked("local use github pi off");
    // It shows at once what was pressed.
    reads(&mut app, "mcp-switch pi ", " off");
    to(&mut app, "tools", 0);
    send_key(&mut app, RETURN, 0);
    until(|| line(&mut app, "mcp-tools ").contains(" open "));
    to(&mut app, "add", SHIFT);
    send_key(&mut app, RETURN, 0);
    see(&mut app, " form\n");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains(" form\n"));
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nmcp-sheet "));
}

/// The pictures of the page in every state, into the folder `MCP_PICTURES`
/// names: none in a suite. `MCP_THEMES` and `MCP_SIZES` say in which, and
/// `MCP_ONLY` has words of the names of those that are wanted.
pub(super) struct Pictures {
    folder: PathBuf,
    themes: Vec<String>,
    sizes: Vec<(u32, u32)>,
    only: Option<String>,
}

impl Pictures {
    pub(super) fn new() -> Pictures {
        let named = |name: &str, plain: &str| std::env::var(name).unwrap_or_else(|_| plain.to_owned());
        let folder = PathBuf::from(std::env::var("MCP_PICTURES").expect("MCP_PICTURES"));
        std::fs::create_dir_all(&folder).unwrap();
        let sizes = named("MCP_SIZES", "1200x800").split(',').map(|size| size.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap())).unwrap()).collect();
        Pictures { folder, themes: named("MCP_THEMES", "dark").split(',').map(str::to_owned).collect(), sizes, only: std::env::var("MCP_ONLY").ok() }
    }

    fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|only| only.split(',').any(|word| name.contains(word)))
    }

    /// The window as it is, in every theme and size, `spot` brought into
    /// sight where there is one.
    ///
    /// One with `!` before it is pressed at each size: a menu closes as the
    /// window gets another one.
    fn take_at(&self, app: &mut App, name: &str, spot: &str) {
        self.take_with(app, name, |app| match spot.strip_prefix('!') {
            Some(spot) => press(app, spot),
            None if !spot.is_empty() => bring(app, spot),
            None => {}
        });
    }

    /// The same, with something done first at each size.
    pub(super) fn take_with(&self, app: &mut App, name: &str, each: impl Fn(&mut App)) {
        if !self.wants(name) {
            return;
        }
        let mine = !line(app, "mcp-sheet ").is_empty();
        let sized = |app: &mut App, width: u32, height: u32| {
            if mine {
                resize(app, width, height);
            } else {
                app.ask(&format!("resize {width} {height}"));
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        };
        for theme in &self.themes {
            app.ask(if theme == "light" { "appearance light" } else { "appearance dark" });
            for (width, height) in &self.sizes {
                sized(app, *width, *height);
                each(app);
                std::thread::sleep(std::time::Duration::from_millis(50));
                let called = format!("{name}-{width}-{theme}");
                app.ask(&format!("frame {}", self.folder.join(format!("{called}.png")).display()));
                std::fs::write(self.folder.join(format!("{called}.txt")), app.scene()).unwrap();
            }
        }
        sized(app, 1200, 800);
    }

    pub(super) fn take(&self, app: &mut App, name: &str) {
        self.take_at(app, name, "");
    }
}

#[test]
#[ignore]
fn pictures_of_the_mcp_servers_page() {
    let pictures = Pictures::new();
    let pair = Pair::new();
    let host = &pair.here;
    agents(host);
    let mut app = window(host);
    // The neighbours it stands beside, and the row in one of them that says
    // what an agent is given.
    let answers = Answers::of(host, EVERY);
    answers.say("list.studio", "");
    app.ask(&format!("mcp-answers {}", answers.0.display()));
    app.ask("settings agents");
    see(&mut app, "\nbutton agents-servers local.claude ");
    pictures.take(&mut app, "neighbour-agents");
    pictures.take_with(&mut app, "neighbour-agents-row", |app| {
        for _ in 0..40 {
            let ([x, y, wide, high], [_, top, _, sheet]) = (place(&line(app, "button agents-servers ")), place(&line(app, "agents page ")));
            if y + 3 * high < top + sheet {
                return;
            }
            app.ask(&format!("wheel {} {} -1", x + wide / 2, top + sheet * 2 / 3));
        }
        panic!("the row never comes into sight: {}", app.scene());
    });
    app.ask("settings projects");
    see(&mut app, "\nprojects-");
    pictures.take(&mut app, "neighbour-projects");
    // Another computer's list on its way, which was never read before.
    answers.say("list", FIRST);
    page(&mut app, &answers);
    see(&mut app, "\nmcp-computer 1 ");
    app.click("mcp-button tab-1");
    says(&mut app, "Reading the servers of studio…");
    pictures.take(&mut app, "reading");
    answers.say("list.studio", FIRST);
    says(&mut app, "every agent on studio has it.");
    app.click("mcp-button tab-0");
    // Before there is any.
    for (name, list, words) in [("first", FIRST, "No MCP servers yet"), ("first-found", FIRST_FOUND, "No MCP servers in your list yet"), ("unreadable", UNREADABLE, "Moonship could not read")] {
        page(&mut app, &Answers::of(host, list));
        app.click("mcp-button tab-0");
        says(&mut app, words);
        pictures.take(&mut app, name);
    }
    // One that went from the list, but not from an agent's own.
    let keeps = "github is out of your list, but still in ~/.codex/config.toml: Codex could not write it.";
    page(&mut app, &Answers::of(host, &EVERY.replacen('{', &format!(r#"{{"note": "{keeps}","#), 1)));
    app.click("mcp-button tab-0");
    says(&mut app, "github is out of your list");
    pictures.take(&mut app, "kept-by-an-agent");
    let answers = Answers::of(host, EVERY);
    // Another computer: older, not reached.
    for (name, answer, words) in [("older", "no: This Moonship does not know that of MCP servers.", "Update Moonship on studio"), ("not-reached", "no: Cannot reach this computer.", "Cannot reach")] {
        app.ask("mcp-answers");
        app.ask("settings agents");
        see(&mut app, "\nagents page ");
        answers.say("list.studio", answer);
        page(&mut app, &answers);
        see(&mut app, "\nmcp-computer 1 ");
        app.click("mcp-button tab-1");
        says(&mut app, words);
        pictures.take(&mut app, name);
        answers.say("list.studio", EVERY);
    }
    page(&mut app, &answers);
    app.click("mcp-button tab-0");
    see(&mut app, "\nmcp-row row-github ");
    for name in ["github", "postgres", "memory", "linear", "sentry", "notion", "figma", "new", "slow", "moved", "tracker", "playwright", "search", "away"] {
        press(&mut app, &format!("row-{name}"));
        see(&mut app, &format!(" chosen=row-{name}\n"));
        see(&mut app, "\nmcp-field name ");
        pictures.take(&mut app, name);
    }
    // Its fields and its tools.
    press(&mut app, "row-github");
    press(&mut app, "tools");
    pictures.take_at(&mut app, "tools", "tools");
    press(&mut app, "tools");
    press(&mut app, "row-search");
    press(&mut app, "eye-0");
    reads(&mut app, "mcp-field value-0 ", " | sk-made-up-0001");
    press(&mut app, "cross-0");
    pictures.take_at(&mut app, "eye", "add-value");
    press(&mut app, "cross-keep-0");
    press(&mut app, "eye-0");
    copy(&mut app, "SEARCH_REGION=eu\\nSEARCH_LIMIT=20");
    press(&mut app, "paste-env");
    pictures.take_at(&mut app, "paste-env", "paste-add");
    send_key(&mut app, ESCAPE, 0);
    press(&mut app, "command");
    app.ask("select-all");
    app.ask("commit node 'open");
    send_key(&mut app, RETURN, 0);
    pictures.take_at(&mut app, "refused", "add-value");
    send_key(&mut app, ESCAPE, 0);
    for name in ["claude-browser", "cursor-context7", "claude-jira"] {
        press(&mut app, &format!("found-{name}"));
        see(&mut app, &format!(" chosen=found-{name}\n"));
        pictures.take(&mut app, &format!("found-{name}"));
    }
    // What goes on.
    answers.say("try", "");
    press(&mut app, "row-github");
    press(&mut app, "try");
    pictures.take(&mut app, "trying");
    says(&mut app, "The first start can take a while");
    pictures.take(&mut app, "trying-long");
    answers.say("signin", r#"{"version":1,"state":"waiting","url":"https://linear.example/authorize","port":0,"left":300,"why":""}"#);
    answers.say("signed", "");
    press(&mut app, "row-linear");
    pictures.take_at(&mut app, "which-profile", "!signin-claude");
    press(&mut app, "signin-claude");
    app.ask("context-choose Work");
    says(&mut app, "Waiting for your browser…");
    pictures.take(&mut app, "waiting");
    see(&mut app, "\nmcp-button back-claude ");
    press(&mut app, "finish-claude");
    pictures.take(&mut app, "waiting-long");
    answers.say("signed", r#"{"version":1,"state":"unsigned","url":"","port":0,"left":0,"why":"The sign-in was not finished."}"#);
    says(&mut app, "The sign-in was not finished.");
    pictures.take(&mut app, "not-finished");
    // What is asked.
    press(&mut app, "remove");
    pictures.take(&mut app, "asks-remove");
    send_key(&mut app, ESCAPE, 0);
    press(&mut app, "row-tracker");
    press(&mut app, "use-agy");
    pictures.take(&mut app, "asks-own");
    send_key(&mut app, ESCAPE, 0);
    // The form: empty, with a line, with several, with what does not read.
    app.click("mcp-button add");
    see(&mut app, " form\n");
    pictures.take(&mut app, "form");
    let written = [("form-one", "claude mcp add github -e GITHUB_TOKEN=<your token> -- npx -y @modelcontextprotocol/server-github"), ("form-address", "https://mcp.example.com/mcp"), ("form-several", r#"{\n  "mcpServers": {\n    "files": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "~/Documents"] },\n    "docs": { "url": "https://docs.example.com/mcp", "headers": { "Authorization": "Bearer YOUR_API_KEY" } },\n    "events": { "type": "sse", "url": "https://events.example.com/sse" },\n    "github": { "command": "github-mcp-server", "args": ["stdio"] }\n  }\n}"#), ("form-unread", "Install it with pip and restart your editor"), ("form-sse", "claude mcp add --transport sse events https://events.example.com/sse")];
    for (name, text) in written {
        press(&mut app, "paste");
        app.ask("select-all");
        app.ask(&format!("paste-lines {text}"));
        if name == "form-several" {
            pictures.take(&mut app, name);
            press(&mut app, "draft-1");
            pictures.take_at(&mut app, "form-open", "add-value");
        } else {
            pictures.take(&mut app, name);
        }
        if name == "form-one" {
            press(&mut app, "save");
            pictures.take(&mut app, "form-missing");
        }
    }
}

/// The same of what agents write in their own lists: long commands, keys, one
/// that is turned off there, one that two of them have, and a list that
/// cannot be changed.
#[test]
#[ignore]
fn pictures_of_what_the_agents_bring() {
    use std::os::unix::fs::PermissionsExt;
    let pictures = Pictures::new();
    let host = Client::new();
    let home = host.0.display().to_string();
    let claudes = r#"{"numStartups": 214, "mcpServers": {
  "github": {"type": "stdio", "command": "docker", "args": ["run", "-i", "--rm", "-e", "GITHUB_PERSONAL_ACCESS_TOKEN", "-e", "GITHUB_TOOLSETS", "-e", "GITHUB_READ_ONLY", "ghcr.io/github/github-mcp-server"], "env": {"GITHUB_PERSONAL_ACCESS_TOKEN": "github_pat_made_up_00000000000000000000", "GITHUB_TOOLSETS": "repos,issues,pull_requests,actions,code_security", "GITHUB_READ_ONLY": "1"}},
  "filesystem": {"type": "stdio", "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "~/Documents/Projects/a-client-with-a-long-name", "~/Downloads", "~/Library/Application Support/Some App"], "env": {}},
  "linear": {"type": "http", "url": "https://mcp.linear.app/mcp"},
  "Sentry": {"type": "sse", "url": "https://mcp.sentry.dev/sse"},
  "postgres_production_read_only": {"type": "stdio", "command": "uvx", "args": ["postgres-mcp", "--access-mode=restricted"], "env": {"DATABASE_URI": "postgresql://reader:made-up@db.example.com:5432/shop?sslmode=require"}}
}}"#;
    let codexs = format!("model = \"gpt-6\"\n\n[mcp_servers.linear]\nurl = \"https://mcp.linear.app/mcp\"\n\n[mcp_servers.context7]\ncommand = \"npx\"\nargs = [\"-y\", \"@upstash/context7-mcp\", \"--api-key\", \"ctx7sk-made-up\"]\nenabled = false\n\n[mcp_servers.figma]\nurl = \"https://mcp.figma.com/mcp\"\nbearer_token_env_var = \"FIGMA_OAUTH_TOKEN\"\nhttp_headers = {{ X-Figma-Region = \"us-east-1\" }}\n\n[mcp_servers.node_repl]\ncommand = \"/Applications/Codex.app/Contents/Resources/node_repl\"\nstartup_timeout_sec = 120\n\n[mcp_servers.node_repl.env]\nNODE_REPL_NODE_MODULE_DIRS = \"/Applications/Codex.app/Contents/Resources/node_modules\"\n\n[projects.\"{home}/web\"]\ntrust_level = \"trusted\"\n");
    let antigravitys = r#"{"mcpServers": {"cloudrun": {"command": "npx", "args": ["-y", "@google-cloud/cloud-run-mcp"], "disabled": true}, "stitch": {"serverUrl": "https://stitch.googleapis.com/mcp", "headers": {"X-Goog-Api-Key": "AIzaSy-made-up"}, "disabledTools": ["delete_project"]}}}"#;
    with_lists(&host, claudes, &codexs, antigravitys);
    std::fs::write(host.0.join("server.pl"), include_str!("../../src/mcp_list/client/server.pl")).unwrap();
    for name in ["npx", "docker"] {
        program(&host.0.join(".local/bin").join(name), &format!("#!/bin/sh\nexec perl '{home}/server.pl' new '{home}/asked'\n"));
    }
    program(&host.0.join(".local/bin/uvx"), "#!/bin/sh\necho 'psycopg.OperationalError: connection to server at \"db.example.com\", port 5432 failed: Connection refused' >&2\nexit 1\n");
    private(&host.0.join("work/config.toml"), "");
    private(&host.0.join("config/profiles"), &format!("[codex@work]\nname = Work\nhome = {home}/work\n"));
    private(&host.0.join("web/.codex/config.toml"), "[mcp_servers.github]\nurl = \"https://github.example/mcp\"\n");
    // The stand-ins come before this computer's own programs.
    let shell = host.0.join("shell/sh");
    std::fs::create_dir_all(host.0.join("shell")).unwrap();
    program(&shell, "#!/bin/sh\nexport PATH=\"$HOME/.local/bin:$PATH\"\nexec /bin/bash --noprofile --norc \"$@\"\n");
    let mut app = App::launch(host.command(&["app", "--control"]).env("SHELL", shell));
    app.ask("resize 1200 800");
    app.ask("focus in");
    app.ask("settings mcp-servers");
    says(&mut app, "of their own");
    pictures.take(&mut app, "live-first");
    let rows: Vec<String> = app.scene().lines().filter_map(|line| Some(line.strip_prefix("mcp-row found-")?.split(' ').next()?.to_owned())).collect();
    for row in &rows {
        press(&mut app, &format!("found-{row}"));
        see(&mut app, &format!(" chosen=found-{row}\n"));
        pictures.take(&mut app, &format!("live-found-{row}"));
    }
    press(&mut app, "take-all");
    see(&mut app, "\nmcp-own add ");
    pictures.take(&mut app, "live-asks-own");
    app.click("mcp-own add");
    until(|| !said(&mut app).contains("Trying…") && !said(&mut app).contains("Adding…"));
    let rows: Vec<String> = app.scene().lines().filter_map(|line| Some(line.strip_prefix("mcp-row row-")?.split(' ').next()?.to_owned())).collect();
    for row in &rows {
        press(&mut app, &format!("row-{row}"));
        see(&mut app, &format!(" chosen=row-{row}\n"));
        see(&mut app, "\nmcp-field name ");
        pictures.take(&mut app, &format!("live-{row}"));
    }
    // Lists that nobody may write.
    let may = |mode: u32| [CODEXS, "work/config.toml", ANTIGRAVITYS].map(|file| std::fs::set_permissions(host.0.join(file), std::fs::Permissions::from_mode(mode)).unwrap());
    may(0o400);
    press(&mut app, "row-filesystem");
    press(&mut app, "use-codex");
    says(&mut app, "could not be changed: Moonship may not write to it.");
    pictures.take(&mut app, "live-closed");
    press(&mut app, "remove");
    see(&mut app, "\nmcp-remove remove ");
    pictures.take(&mut app, "live-asks-remove");
    app.click("mcp-remove remove");
    says(&mut app, "is out of your list, but still in");
    pictures.take(&mut app, "live-kept");
    press(&mut app, "add");
    see(&mut app, " form\n");
    app.ask("commit npx -y notes-server");
    reads(&mut app, "mcp-field name ", " | notes");
    app.ask("command 23");
    see(&mut app, "An MCP server you did not add is lost.");
    pictures.take(&mut app, "live-asks-quit");
    app.click("quit stay");
    may(0o600);
}
