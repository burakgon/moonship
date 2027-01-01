//! Moonship set up in the agents of several computers with one yes: the line
//! at the Sidebar's foot, the card it opens, the rows of Settings › Agents,
//! and what a computer that was away is told as it comes back. Each computer
//! is a home of its own; no real agent is in it.
use super::accounts_elsewhere::furnish;
use super::computers_card::line;
use super::placing::{leads, program, reaches, servers};
use super::talking::{open, press};
use super::versions::{guarded, open_page};
use super::*;
use std::time::{Duration, Instant};

/// A computer's Claude Code with two accounts, its Codex and its Pi.
pub(super) const FOUR: &str = "[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\n\n[codex]\nname = Codex\n\n[pi]\nname = Pi\n";
const TWO: &str = "[claude]\nname = Personal\n\n[codex]\nname = Codex\n";

/// The command of the App's menu that opens the card.
pub(super) const SET_UP_YOUR_AGENTS: &str = "52";

/// The skill of an earlier Moonship.
const EARLIER_SKILL: &str = include_str!("../../skills/moonship-v9.md");

/// This computer and those it is connected with.
pub(super) struct Computers {
    pub(super) here: Client,
    there: Vec<(&'static str, Client)>,
}

/// Which Moonship a computer has.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Has {
    This,
    /// One that does not know of this, by its number.
    Earlier(&'static str),
}

impl Computers {
    /// Here are four accounts of three agents; over there Claude Code and
    /// Codex.
    pub(super) fn new(names: &[(&'static str, Has)]) -> Self {
        let here = Client::new();
        four(&here);
        // Each is reached by its name.
        let ssh = r#"host=""; seen=""
for word; do [ -n "$seen" ] && [ -z "$host" ] && host="$word"; [ "$word" = -- ] && seen=1; done
exec "HERE/ssh-${host#*@}" "$@""#;
        program(&here.0.join("ssh"), &ssh.replace("HERE", here.0.to_str().unwrap()));
        servers(&here);
        terminal_in(&here, "Orbit", "Shell");
        let mut lab = Self { here, there: Vec::new() };
        for &(name, has) in names {
            lab.joins(name, has);
        }
        lab
    }

    /// One more computer that can be reached.
    fn stands(&mut self, name: &'static str, has: Has) {
        let there = Client::new();
        furnish(&there, TWO, &[(".claude", "alex@example.com"), (".codex", "alex@example.com")]);
        leads(&self.here.0.join(format!("ssh-{name}")), &there, "Linux x86_64");
        gets(&there, has);
        self.there.push((name, there));
    }

    /// The same, and this one is connected with it from now on.
    pub(super) fn joins(&mut self, name: &'static str, has: Has) {
        self.stands(name, has);
        self.here.ok(&["bridge", "add", name, &format!("ada@{name}")]);
        self.connects(name);
    }

    pub(super) fn connects(&self, name: &str) {
        let out = reaches(&self.here, &["bridge", "connect", name]).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }

    pub(super) fn there(&self, name: &str) -> &Client {
        &self.there.iter().find(|(other, _)| *other == name).unwrap().1
    }

    /// Whether the line to it can be made; the one there is goes with it.
    pub(super) fn away(&self, name: &str, is: bool) {
        let file = self.there(name).0.join("away");
        if is {
            std::fs::write(file, "").unwrap();
            self.here.ok(&["bridge", "disconnect", name]);
        } else {
            std::fs::remove_file(file).unwrap();
        }
    }

    pub(super) fn window(&self) -> App {
        let mut app = App::launch(guarded(&mut reaches(&self.here, &["app", "--control"])));
        app.ask("resize 1280 800");
        app.ask("focus in");
        until(|| app.scene().contains("\npane "));
        app
    }
}

/// Four accounts of three agents on `host`.
pub(super) fn four(host: &Client) {
    furnish(host, FOUR, &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example"), (".codex", "alex@example.com")]);
    std::fs::create_dir_all(host.0.join(".pi/agent")).unwrap();
}

/// Puts a Moonship on `there`, where SSH finds it.
pub(super) fn gets(there: &Client, has: Has) {
    let (at, bin) = (there.0.join(".local/bin/moonship"), env!("CARGO_BIN_EXE_moonship"));
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    match has {
        Has::This => program(&at, &format!("exec '{bin}' \"$@\"")),
        Has::Earlier(version) => {
            let [ask, tell] = Pair::as_of(version);
            program(&super::placing::put_by_moonship(there), &format!("[ \"$1\" = --version ] && echo Moonship {version}.0 && exit\n[ \"$1 $2\" = \"bridge serve\" ] || exec '{bin}' \"$@\"\n{ask}'{bin}' \"$@\"{tell}"));
        }
    }
}

/// Which of Moonship's is in the agents of `host`: its skills, its hooks,
/// Claude Code's mod and Pi's extension.
pub(super) fn put_on(host: &Client) -> Vec<&'static str> {
    let has = |file: &str, words: &str| std::fs::read_to_string(host.0.join(file)).is_ok_and(|text| text.contains(words));
    [
        (".claude/skills/moonship/SKILL.md", "name: moonship"),
        (".claude/settings.json", "hook claude"),
        (".claude-work/skills/moonship/SKILL.md", "name: moonship"),
        (".claude-work/settings.json", "hook claude"),
        (".agents/skills/moonship/SKILL.md", "name: moonship"),
        (".codex/hooks.json", "hook codex"),
        ("state/claude-mod/.claude-plugin/plugin.json", "moonship"),
        (".pi/agent/extensions/moonship.js", "moonship"),
    ].into_iter().filter(|(file, words)| has(file, words)).map(|(file, _)| file).collect()
}

/// All of it, on the computer here and on one of the others.
const ALL_HERE: usize = 8;
const ALL_THERE: usize = 5;

/// What the line at the Sidebar's foot says; empty where there is none.
pub(super) fn foot(app: &mut App) -> String {
    told(app, "button others ")
}

/// What stands after the place in the line of the scene that starts so.
fn told(app: &mut App, start: &str) -> String {
    let scene = app.scene();
    scene.lines().find(|line| line.starts_with(start)).and_then(|line| line.splitn(7, ' ').nth(6)).unwrap_or_default().to_owned()
}

#[track_caller]
pub(super) fn foot_says(app: &mut App, words: &str) {
    let deadline = patience();
    while foot(app) != words {
        assert!(Instant::now() < deadline, "the Sidebar never said {words:?}: {}", app.scene());
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// The row of a computer on the card: how it is marked, and what it says.
pub(super) fn row(app: &mut App, computer: &str) -> String {
    told(app, &format!("setup-row {computer} "))
}

#[track_caller]
pub(super) fn row_says(app: &mut App, computer: &str, so: impl Fn(&str) -> bool) {
    let deadline = patience();
    loop {
        let now = row(app, computer);
        if so(&now) {
            return;
        }
        assert!(Instant::now() < deadline, "{computer} stays {now:?}: {}", app.scene());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What was said of the agents of `host`, as Moonship keeps it there.
fn said(host: &Client) -> Option<bool> {
    let note = std::fs::read_to_string(host.0.join("state/agent-setup")).unwrap_or_default();
    [true, false].into_iter().find(|said| note.contains(&format!("\"said\": {said}")))
}

/// Waits until all of it is there, or none.
#[track_caller]
fn has(host: &Client, n: usize) {
    let deadline = patience();
    while put_on(host).len() != n {
        assert!(Instant::now() < deadline, "not {n} of it, but {:?}", put_on(host));
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn one_yes_sets_up_every_agent_and_account_of_every_computer() {
    let lab = Computers::new(&[("studio", Has::This)]);
    let studio = lab.there("studio");
    let mut app = lab.window();
    // The Sidebar says of which computers they do not know Moonship: no
    // card comes by itself, and nothing is put anywhere.
    foot_says(&mut app, "Set Up Agents on 2 Computers");
    assert!(!app.scene().contains("\nsetup card "));
    assert_eq!((put_on(&lab.here), put_on(studio)), (vec![], vec![]));
    app.click("button others");
    see(&mut app, "\nsetup card ");
    let card = line(&mut app, "setup card");
    assert!(card.ends_with(" Set up your agents on 2 computers?"), "{card}");
    row_says(&mut app, "local", |row| row.starts_with("on | ") && row.ends_with(" | Claude Code (2 accounts), Codex, Pi"));
    row_says(&mut app, "studio", |row| row == "on | studio | Claude Code, Codex");
    app.click("setup go");
    has(&lab.here, ALL_HERE);
    has(studio, ALL_THERE);
    // It went well: the card goes by itself, and one sentence is left.
    until(|| !app.scene().contains("\nsetup card "));
    see(&mut app, "Your agents are set up on 2 computers. Codex asks once whether it may run Moonship’s hook.");
    until(|| foot(&mut app).is_empty());
    // An account and an agent that come later have it with nothing pressed.
    for folder in [".claude-work", ".pi/agent"] {
        std::fs::create_dir_all(studio.0.join(folder)).unwrap();
    }
    studio.ok(&["profiles", "add", "claude", "Work", "home", "~/.claude-work"]);
    has(studio, ALL_HERE);
    assert!(foot(&mut app).is_empty());
}

#[test]
fn one_that_is_away_one_with_an_earlier_moonship_and_one_that_fails_are_each_told_as_they_are() {
    let mut lab = Computers::new(&[("attic", Has::This), ("barn", Has::Earlier("0.42")), ("shed", Has::This)]);
    lab.away("attic", true);
    // Its settings are not JSON: the hook cannot be put there.
    let settings = lab.there("shed").0.join(".claude/settings.json");
    std::fs::write(&settings, "{ not json").unwrap();
    let mut app = lab.window();
    // One with an earlier Moonship tells nothing of its agents: the line
    // about that comes first, and this one after it.
    foot_says(&mut app, &format!("Update barn · {}", version!()));
    app.click("button others-away");
    foot_says(&mut app, "Set Up Agents on 2 Computers");
    app.click("button others");
    row_says(&mut app, "attic", |row| row == "on | attic | Not connected. It is set up when it comes back.");
    row_says(&mut app, "barn", |row| row == "on | barn | Moonship is updated there first.");
    row_says(&mut app, "shed", |row| row == "on | shed | Claude Code, Codex");
    app.click("setup go");
    has(&lab.here, ALL_HERE);
    has(lab.there("barn"), ALL_THERE);
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{ not json");
    row_says(&mut app, "shed", |row| row.starts_with("failed | shed | Cannot change ~/.claude/settings.json: "));
    row_says(&mut app, "barn", |row| row.starts_with("done | "));
    row_says(&mut app, "attic", |row| row.starts_with("waits | "));
    assert!(line(&mut app, "setup card").ends_with(" Not all of your agents are set up"), "{}", app.scene());
    // Mended by the person, it goes with the same press.
    std::fs::write(&settings, "{}\n").unwrap();
    app.click("setup-again shed");
    until(|| !app.scene().contains("\nsetup card "));
    has(lab.there("shed"), ALL_THERE);
    // The one that was away has it as it comes back, without a word.
    assert_eq!(put_on(lab.there("attic")), Vec::<&str>::new());
    lab.away("attic", false);
    lab.connects("attic");
    has(lab.there("attic"), ALL_THERE);
    // So has one that is added after that.
    lab.joins("loft", Has::This);
    has(lab.there("loft"), ALL_THERE);
    // What was said of the one that was updated goes by itself.
    until(|| foot(&mut app).is_empty());
    assert!(!app.scene().contains("\nsetup card "), "{}", app.scene());
}

#[test]
fn a_no_is_one_for_the_computers_it_names_and_settings_still_offers_it() {
    let lab = Computers::new(&[("studio", Has::This)]);
    let mut app = lab.window();
    foot_says(&mut app, "Set Up Agents on 2 Computers");
    app.click("button others-away");
    until(|| foot(&mut app).is_empty());
    // Each keeps it itself: another window is told the same.
    until(|| said(&lab.here) == Some(false) && said(lab.there("studio")) == Some(false));
    drop(app);
    let mut app = lab.window();
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(foot(&mut app), "");
    assert_eq!((put_on(&lab.here), put_on(lab.there("studio"))), (vec![], vec![]));
    open_page(&mut app);
    see(&mut app, "\nagents-not-set-up | These agents are not set up for Moonship.\n");
    app.click("button agents-set-up-all");
    row_says(&mut app, "studio", |row| row.starts_with("off | "));
    app.click("setup-tick local");
    app.click("setup go");
    has(&lab.here, ALL_HERE);
    until(|| !app.scene().contains("\nsetup card "));
    assert_eq!(put_on(lab.there("studio")), Vec::<&str>::new());
}

/// Where nothing is open yet the page for new work is in front, and the card
/// over it has what is pressed and typed.
#[test]
fn the_card_over_the_page_for_new_work_has_its_presses_and_keys() {
    let host = Client::new();
    four(&host);
    let mut app = App::launch(guarded(&mut host.command(&["app", "--control"])));
    app.ask("resize 1280 800");
    see(&mut app, "\nnew-composer page ");
    foot_says(&mut app, "Set Up Your Agents");
    for escape in [true, false] {
        app.click("button others");
        see(&mut app, "\nsetup close ");
        if escape { press(&mut app, 0x35, 0, ["\u{1b}"; 3]) } else { app.click("setup close") }
        until(|| !app.scene().contains("\nsetup card "));
    }
    // Nothing of it goes to the page: Return says yes, a letter is nobody's.
    app.click("button others");
    see(&mut app, "\nsetup go ");
    app.ask("commit hello");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    has(&host, ALL_HERE);
    until(|| !app.scene().contains("\nsetup card "));
    let scene = app.scene();
    assert!(scene.contains("\nnew-composer page ") && !scene.contains("hello"), "{scene}");
}

/// The Welcome page says what it is good for until it is there, and opens the
/// same card.
#[test]
fn the_welcome_page_says_what_it_is_good_for_and_then_that_it_is_there() {
    let host = Client::new();
    four(&host);
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::launch(guarded(&mut host.command(&["app", "--control"])));
    app.ask("resize 1280 800");
    until(|| app.scene().contains("\npane "));
    app.ask("command 360");
    see(&mut app, "\nwelcome-page ");
    app.click("welcome-step command");
    see(&mut app, "\nwelcome-says Agent setup: Your agents can ask each other, use the browser and run servers in tabs.\n");
    assert!(line(&mut app, "welcome-button skill").ends_with(" Set Up…"), "{}", app.scene());
    app.click("welcome-button skill");
    see(&mut app, "\nsetup go ");
    app.click("setup go");
    has(&host, ALL_HERE);
    see(&mut app, "\nwelcome-says Agent setup: ✓ Set up\n");
    assert!(line(&mut app, "welcome-button skill").ends_with(" Show"), "{}", app.scene());
}

/// The same computer's agents set up from two windows in the same moment, one
/// of its own and one of another computer's: everything is there once, and
/// whole.
#[test]
fn a_yes_in_the_windows_of_two_computers_at_once_puts_everything_there_once() {
    let lab = Computers::new(&[("studio", Has::This)]);
    let studio = lab.there("studio");
    let mut here = lab.window();
    let mut there = App::launch(guarded(&mut studio.command(&["app", "--control"])));
    there.ask("resize 1280 800");
    foot_says(&mut here, "Set Up Agents on 2 Computers");
    foot_says(&mut there, "Set Up Your Agents");
    for app in [&mut here, &mut there] {
        app.click("button others");
        see(app, "\nsetup card ");
    }
    here.click("setup go");
    there.click("setup go");
    has(&lab.here, ALL_HERE);
    has(studio, ALL_THERE);
    for app in [&mut here, &mut there] {
        // The one that came second may find it done before its press: its
        // card says so, and waits for the person.
        until(|| told(app, "setup card ").is_empty() || !app.scene().contains("\nsetup go "));
        if told(app, "setup card ") == "Your agents are set up" && app.scene().contains(" Done\n") {
            press(app, 0x35, 0, ["\u{1b}"; 3]);
        }
        until(|| told(app, "setup card ").is_empty() && foot(app).is_empty());
    }
    let read = |host: &Client, file: &str| std::fs::read_to_string(host.0.join(file)).unwrap();
    for host in [&lab.here, studio] {
        for (file, hook) in [(".claude/settings.json", "hook claude"), (".codex/hooks.json", "hook codex")] {
            let text = read(host, file);
            assert_eq!(text.matches(hook).count(), 1, "{text}");
        }
        assert_eq!(said(host), Some(true));
    }
    assert_eq!(read(studio, ".claude/skills/moonship/SKILL.md"), read(&lab.here, ".claude/skills/moonship/SKILL.md"));
}

/// The same from a shell: each computer with a line for each file, one that
/// is away as it comes back; and an agent says it for nobody.
#[test]
fn a_shell_sets_the_agents_of_every_computer_up_and_an_agent_does_not() {
    let lab = Computers::new(&[("attic", Has::This), ("studio", Has::This)]);
    lab.away("attic", true);
    let refused = lab.here.ok(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "skill", "setup", "--everywhere"]);
    // Wherever its lines are broken.
    let whole = |text: &str| text.split_whitespace().collect::<String>();
    until(|| whole(&lab.here.ok(&["read", refused.trim()])).contains(&whole("so nothing there can change how agents are set up on other computers")));
    assert_eq!((put_on(&lab.here), put_on(lab.there("studio"))), (vec![], vec![]));
    let out = reaches(&lab.here, &["skill", "setup", "--everywhere"]).output().unwrap();
    let (told, more) = (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned());
    assert!(out.status.success(), "{told}{more}");
    let mine = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
    for line in [format!("{mine}\tclaude@work\thook\tadded\t~/.claude-work/settings.json"), "studio\tcodex\thook\tadded\t~/.codex/hooks.json".to_owned()] {
        assert!(told.lines().any(|said| said == line), "{line:?} in {told}");
    }
    assert!(more.contains("attic is not connected. It is set up when it comes back."), "{more}");
    has(&lab.here, ALL_HERE);
    has(lab.there("studio"), ALL_THERE);
    let app = lab.window();
    lab.away("attic", false);
    lab.connects("attic");
    has(lab.there("attic"), ALL_THERE);
    drop(app);
    let out = reaches(&lab.here, &["skill", "status", "--everywhere", "--json"]).output().unwrap();
    let told = String::from_utf8(out.stdout).unwrap();
    assert!(told.contains("\"computer\":\"studio\"") && told.contains("\"computer\":\"attic\"") && !told.contains("\"never\""), "{told}");
}

/// The form of a new computer has a tick for its agents, on where this
/// computer's are set up.
#[test]
fn a_computer_is_added_with_its_agents_unless_the_tick_is_taken_off() {
    let mut lab = Computers::new(&[]);
    lab.here.ok(&["skill", "setup"]);
    lab.stands("shed", Has::This);
    lab.stands("studio", Has::This);
    let mut app = lab.window();
    for (name, on) in [("studio", false), ("shed", true)] {
        app.ask("computers");
        app.click("computers-add");
        until(|| line(&mut app, "computers-set-up").contains(" on "));
        if !on {
            app.click("computers-set-up");
            until(|| line(&mut app, "computers-set-up").contains(" off "));
        }
        app.click("computers-field address");
        app.ask(&format!("commit ada@{name}"));
        app.click("computers-main");
        until(|| app.scene().contains(&format!("active-computer {name} ")));
        until(|| said(lab.there(name)) == Some(on));
    }
    has(lab.there("shed"), ALL_THERE);
    assert_eq!(put_on(lab.there("studio")), Vec::<&str>::new());
    // Nor does the Sidebar speak of the one that was left out.
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(foot(&mut app), "");
}

/// A folder of a computer whose Codex is a stand-in, with a Terminal in it;
/// and Codex set up there, which it is still to be told of.
fn with_a_codex() -> (Client, App) {
    let host = Client::new();
    install_in(&host, "codex", include_str!("../chat/shared.pl"));
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(host.0.join(".codex")).unwrap();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "agents-open-as = chat\n").unwrap();
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    for words in [&["open", "--", "cat"][..], &["skill", "setup"]] {
        let out = host.command(words).env("PATH", &path).current_dir(&folder).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let mut app = open(&host);
    app.ask("focus in");
    (host, app)
}

/// What the chat in front says over its field of Codex and the hook.
fn hook_line(app: &mut App) -> Option<String> {
    app.scene().lines().find(|line| line.starts_with("talk-notice ") && line.contains(" hook | ")).map(str::to_owned)
}

/// A chat with Codex in a tab of its own, and its Terminal.
fn codex_chat(host: &Client, app: &mut App) -> String {
    let chats = |host: &Client| host.ok(&["layout"]).lines().filter_map(|line| Some(line.strip_prefix("chat ")?.split(' ').next()?.to_owned())).collect::<Vec<_>>();
    let before = chats(host);
    until(|| app.new_tab().contains(&"Codex".to_owned()));
    app.pick("Codex");
    until(|| chats(host).len() > before.len());
    see(app, "\ntalk-composer ");
    chats(host).into_iter().find(|id| !before.contains(id)).unwrap()
}

/// Codex runs a hook only after it asked about it, and it asks in a Terminal
/// alone: a chat says so, until its person goes on, and no other does after
/// it.
#[test]
fn a_chat_with_codex_says_once_that_it_was_not_told_of_the_hook() {
    let (host, mut app) = with_a_codex();
    codex_chat(&host, &mut app);
    until(|| hook_line(&mut app).is_some_and(|line| line.ends_with(" hook | Codex has not been told yet that it may run Moonship’s hook.")));
    // Codex itself comes beside the chat, and the line stays: it may be left
    // there without an answer.
    app.click("talk-dock approve");
    let screens = || host.ok(&["layout"]).lines().filter_map(|line| Some(host.ok(&["read", line.strip_prefix("tab ")?.split(' ').next()?]))).collect::<Vec<_>>();
    let deadline = patience();
    while !screens().iter().any(|screen| screen.contains("Stand-in Codex in a terminal")) {
        assert!(Instant::now() < deadline, "Codex never came: {:?}", screens());
        std::thread::sleep(Duration::from_millis(50));
    }
    let chat = codex_chat(&host, &mut app);
    until(|| hook_line(&mut app).is_some());
    app.ask("commit hello");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.ok(&["chat", "read", &chat, "--json"]).contains("\"text\":\"hello\""));
    until(|| hook_line(&mut app).is_none());
    codex_chat(&host, &mut app);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(hook_line(&mut app), None);
    // The page goes on saying it.
    let note = std::fs::read_to_string(host.0.join("state/agent-setup")).unwrap();
    assert!(note.contains("\"heard\": ["), "{note}");
}

/// Told that it may, Codex runs the hook as its next conversation begins,
/// and the hook has Moonship look: the line goes by itself.
#[test]
fn the_line_of_codexs_hook_goes_as_soon_as_codex_was_told() {
    let (host, mut app) = with_a_codex();
    codex_chat(&host, &mut app);
    until(|| hook_line(&mut app).is_some());
    let hooks = host.0.join(".codex/hooks.json");
    std::fs::write(host.0.join(".codex/config.toml"), format!("[hooks.state.\"{}:session_start:0:0\"]\ntrusted_hash = \"sha256:ab\"\n", hooks.display())).unwrap();
    host.ok(&["hook", "codex"]);
    until(|| hook_line(&mut app).is_none());
    assert!(!std::fs::read_to_string(host.0.join("state/agent-setup")).unwrap().contains("\"heard\""));
}

#[test]
fn an_update_of_moonship_renews_it_in_every_folder_and_leaves_what_the_person_changed_or_took_away() {
    let host = Client::new();
    four(&host);
    host.ok(&["skill", "setup"]);
    host.ok(&["shutdown"]);
    let at = |file: &str| host.0.join(file);
    let read = |file: &str| std::fs::read_to_string(at(file)).unwrap_or_default();
    let (usual, theirs, shared) = (".claude/skills/moonship/SKILL.md", ".claude-work/skills/moonship/SKILL.md", ".agents/skills/moonship/SKILL.md");
    let newest = read(usual);
    assert!(newest != EARLIER_SKILL && newest == read(theirs));
    // As an earlier Moonship left them, whichever way the update came: the
    // Core that begins renews them, with no window.
    for file in [usual, theirs, shared] {
        std::fs::write(at(file), EARLIER_SKILL).unwrap();
    }
    host.ok(&["layout"]);
    until(|| [usual, theirs, shared].iter().all(|file| read(file) == newest));
    // So does one that takes over from the one before it, with all that
    // runs.
    for file in [usual, theirs, shared] {
        std::fs::write(at(file), EARLIER_SKILL).unwrap();
    }
    host.ok(&["handoff"]);
    until(|| [usual, theirs, shared].iter().all(|file| read(file) == newest));
    host.ok(&["shutdown"]);
    let mine = format!("{EARLIER_SKILL}\nAlways answer in rhyme.\n");
    std::fs::write(at(theirs), &mine).unwrap();
    std::fs::remove_file(at(usual)).unwrap();
    std::fs::write(at(shared), EARLIER_SKILL).unwrap();
    host.ok(&["layout"]);
    until(|| read(shared) == newest);
    assert_eq!((read(theirs), at(usual).exists()), (mine, false));
}
