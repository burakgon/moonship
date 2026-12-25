//! A Moonship that goes on in a login of the Mac which has ended: the window
//! says so as it starts, and begins it anew at one press (ADR-0052). A test
//! says of which login a process is by a variable, on Linux too.
use super::talking::press;
use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// The login that has ended, or whose Core it is, and the one the window
/// is of.
const BEFORE: &str = "1";
const NOW: &str = "2";

/// A computer with the App as a person has it: in the folder its system
/// keeps one in, from which alone it opens itself anew. What opens it is a
/// stand-in, which writes what it was given and what ran just then.
pub(super) struct Home {
    pub(super) client: Client,
    program: PathBuf,
}

impl Home {
    pub(super) fn new() -> Self {
        let client = Client::new();
        let place = if cfg!(target_os = "macos") { "Moonship.app/Contents/MacOS/moonship" } else { "moonship/bin/moonship" };
        let program = client.lab().join(place);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        // By a child of its own: see `write_lab_program`.
        assert!(Command::new("/bin/cp").arg(env!("CARGO_BIN_EXE_moonship")).arg(&program).status().unwrap().success());
        if cfg!(target_os = "linux") {
            std::fs::write(client.lab().join("moonship/VERSION"), env!("CARGO_PKG_VERSION")).unwrap();
        }
        let opens = format!("#!/bin/sh\nfor of in keeper core; do\n  pid=$(cat '{run}/'$of.pid 2>/dev/null) && kill -0 \"$pid\" 2>/dev/null && echo \"$of runs\" >> '{lab}/opened'\ndone\necho \"$1\" >> '{lab}/opened'\n", run = client.0.join("r").display(), lab = client.lab().display());
        write_lab_program(&client.lab().join("open"), &opens);
        std::fs::create_dir_all(client.0.join("config")).unwrap();
        Self { client, program }
    }

    /// A command of the App's own program, of the login `login`.
    fn command(&self, login: &str, args: &[&str]) -> Command {
        let like = self.client.command(args);
        let mut command = Command::new(&self.program);
        command.args(like.get_args());
        for (name, value) in like.get_envs() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        command.env("MOONSHIP_TEST_LOGIN", login).env("MOONSHIP_TEST_OPEN", self.client.lab().join("open"));
        command
    }

    fn ok(&self, login: &str, args: &[&str]) -> String {
        let out = self.command(login, args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// A Terminal of the login that has ended, where the first begins the
    /// Keeper.
    fn opened(&self, words: &[&str]) -> String {
        self.ok(BEFORE, &[&["open", "--tab", "--"], words].concat())
    }

    /// The same with a shell in `folder`.
    pub(super) fn shell_in(&self, folder: &Path) {
        let out = self.command(BEFORE, &["open", "--tab", "--", "/bin/sh"]).current_dir(folder).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }

    fn window(&self) -> App {
        App::launch(&mut self.command(NOW, &["app", "--control"]))
    }

    /// The same with the programs in the home folder, and told later where
    /// it asks to start the Terminals again.
    pub(super) fn window_told_later(&self) -> App {
        let path = format!("{}:/usr/bin:/bin", self.client.0.display());
        let mut app = App::launch(self.command(NOW, &["app", "--control"]).env("PATH", path));
        see(&mut app, "\nagain card ");
        app.click("again later");
        app
    }

    /// Ends the Terminals and opens the App as the window asked for:
    /// `words` as it told them.
    fn helper(&self, window: u32, words: &str) -> std::process::Child {
        let window = window.to_string();
        let args: Vec<&str> = ["relaunch", &window].into_iter().chain(words.split(' ')).collect();
        self.command(NOW, &args).spawn().unwrap()
    }

    fn bundle(&self) -> &Path {
        self.program.ancestors().nth(if cfg!(target_os = "macos") { 3 } else { 2 }).unwrap()
    }

    fn keeper(&self) -> u32 {
        std::fs::read_to_string(self.client.0.join("r/keeper.pid")).unwrap().trim().parse().unwrap()
    }

    /// What the stand-in for what opens the App wrote.
    fn openings(&self) -> Vec<String> {
        std::fs::read_to_string(self.client.lab().join("opened")).unwrap_or_default().lines().map(str::to_owned).collect()
    }
}

fn runs(pid: u32) -> bool {
    Command::new("kill").args(["-0", &pid.to_string()]).stderr(std::process::Stdio::null()).status().unwrap().success()
}

fn signal(pid: u32, signal: &str) {
    assert!(Command::new("kill").args([signal, &pid.to_string()]).status().unwrap().success());
}

/// What the question says, line by line.
fn said(app: &mut App) -> Vec<String> {
    app.scene().lines().filter_map(|line| line.strip_prefix("again-says ")).map(str::to_owned).collect()
}

/// Whether the window asks, or a row of its list leads to the question.
fn offers(app: &mut App) -> bool {
    let scene = app.scene();
    scene.contains("\nagain card ") || scene.contains("Start the Terminals again")
}

/// The words the window gives its helper, once it was told to start again.
#[track_caller]
fn given(app: &mut App) -> String {
    let mut told = String::new();
    until(|| {
        told = app.ask("relaunched").trim().strip_prefix("ok").unwrap().trim().to_owned();
        !told.is_empty()
    });
    told
}

const WHERE: &str = "Plain They run in an earlier login of this Mac. There ssh, the keychain and some sign-ins may not work.";
const BACK: &str = "Plain Your tabs come back. The text in the Terminals does not.";

#[test]
fn a_core_of_another_login_is_asked_about_as_the_window_starts_and_later_leaves_a_row() {
    let home = Home::new();
    let id = home.opened(&["sleep", "600"]);
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    assert_eq!(said(&mut app), [WHERE, "Busy sleep is still running.", BACK]);
    // It came by itself: a Return typed by habit is no answer.
    assert!(app.scene().lines().any(|line| line.starts_with("again card ") && line.ends_with(" none Start the Terminals again?")), "{}", app.scene());
    send_key(&mut app, 0x24, 0);
    assert!(app.scene().contains("\nagain card "));
    app.click("again later");
    assert!(!app.scene().contains("\nagain card "), "{}", app.scene());
    // The row stays, and leads back.
    see(&mut app, "\nbutton notice ");
    assert!(app.scene().contains("Start the Terminals again…"), "{}", app.scene());
    std::thread::sleep(Duration::from_millis(400));
    assert!(!app.scene().contains("\nagain card "), "it asked again by itself");
    app.click("button notice");
    see(&mut app, "\nagain card ");
    // Asked for, Return answers it.
    assert!(app.scene().contains(" again Start the Terminals again?"), "{}", app.scene());
    app.click("again later");
    // The next start asks again; one of the Core's own login never does.
    assert_eq!(app.ask("relaunched").trim(), "ok");
    drop(app);
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    drop(app);
    let mut app = App::launch(&mut home.command(BEFORE, &["app", "--control"]));
    see(&mut app, &format!("\npane {id} "));
    std::thread::sleep(Duration::from_millis(400));
    assert!(!offers(&mut app), "{}", app.scene());
}

#[test]
fn started_again_every_tab_comes_back_in_its_folder_and_the_other_login_holds_nothing() {
    let home = Home::new();
    let folder = home.client.0.join("Şehir işi");
    std::fs::create_dir(&folder).unwrap();
    let in_folder = home.command(BEFORE, &["open", "--tab", "--", "sleep", "600"]).current_dir(&folder).output().unwrap();
    assert!(in_folder.status.success());
    let second = home.opened(&["sh", "-c", "trap '' HUP; sleep 600"]);
    home.ok(BEFORE, &["rename", &second, "Uzun iş"]);
    let before = home.keeper();
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    app.click("again again");
    let words = given(&mut app);
    assert!(words.starts_with(&format!("{} {before} ", home.bundle().display())), "{words}");
    // Told twice, it still opens once.
    assert!(!app.scene().contains("\nagain card "));
    let window = app.child.id();
    let mut helper = home.helper(window, &words);
    // While the window is there, nothing ends.
    std::thread::sleep(Duration::from_millis(300));
    assert!(runs(before) && home.openings().is_empty());
    drop(app);
    assert!(helper.wait().unwrap().success());
    // The Keeper and the Core were gone as the App was opened.
    assert_eq!(home.openings(), [home.bundle().display().to_string()]);
    assert!(!runs(before));
    // The App it opens begins its own, and the tabs are there, once.
    let mut app = home.window();
    see(&mut app, "\npane ");
    let after = home.keeper();
    assert!(after != before && runs(after));
    until(|| home.ok(NOW, &["layout"]).matches("tab ").count() == 2);
    std::thread::sleep(Duration::from_millis(400));
    assert!(!offers(&mut app) && app.scene().contains("Uzun iş"), "{}", app.scene());
    let tabs: Vec<String> = home.ok(NOW, &["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).map(|id| id.split(' ').next().unwrap().to_owned()).collect();
    for id in &tabs {
        home.ok(NOW, &["write", id, "pwd\r"]);
    }
    until_written(&home.client, &tabs[0], &folder.display().to_string());
    // A second helper, of a second press or another window, finds another
    // Keeper, and only opens the App.
    assert!(home.helper(window, &words).wait().unwrap().success());
    assert!(runs(after));
    assert_eq!(home.openings().last(), Some(&home.bundle().display().to_string()));
    assert_eq!(home.ok(NOW, &["layout"]).matches("tab ").count(), 2);
}

/// Claude Code in a Terminal, as far as this window can tell: idle under the
/// word it has for itself, its conversation known, and words on the line a
/// message is typed on.
const TYPED: &str = r#"#!/bin/sh
b64() { printf %s "$1" | base64 | tr -d '\n'; }
"$HOME/.local/bin/osc7577" $$ "$(date +%s)" "argv=$(b64 claude),$(b64 --resume),$(b64 "$2")"
printf '\033]7501;state=idle:app=claude-code\033\\'
rule=$(printf '%*s' "$(stty size | cut -d' ' -f2)" '' | sed 's/ /─/g')
printf '%s\r\n❯ half a thought\r\n%s\r\n' "$rule" "$rule"
read line
"#;

#[test]
fn agents_at_work_words_not_sent_and_a_temp_project_are_named_and_conversations_come_back() {
    const CONVERSATION: &str = "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d";
    let home = Home::new();
    crate::made_up::agent(&home.client.0, "codex");
    let bin = home.client.0.join(".local/bin");
    let resting = home.opened(&[bin.join("codex").to_str().unwrap(), "resume", CONVERSATION]);
    until_written(&home.client, &resting, "resumed codex");
    write_lab_program(&bin.join("claude"), TYPED);
    let typed = home.opened(&[bin.join("claude").to_str().unwrap(), "--resume", CONVERSATION]);
    until_written(&home.client, &typed, "half a thought");
    home.ok(BEFORE, &["rename", &typed, "Fix login"]);
    let works = home.opened(&["sh", "-c", r"printf '\033]7501;state=working:app=claude-code\033\\'; read line"]);
    home.ok(BEFORE, &["rename", &works, "Rebase"]);
    let loose = home.client.0.join("Loose");
    std::fs::create_dir(&loose).unwrap();
    assert!(home.command(BEFORE, &["projects", "temp"]).current_dir(&loose).output().unwrap().status.success());
    home.ok(BEFORE, &["focus", &resting]);
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    // An agent that rests is no loss: it is there again. One that told no
    // way back is a shell then.
    assert_eq!(said(&mut app), [
        WHERE,
        "Busy Claude Code is still working.",
        "Lost What you typed in “Fix login” and did not send is lost.",
        "Lost The tab of a temp project does not come back. Its folder stays.",
        "Plain The conversation in “Rebase” does not come back by itself.",
        "Plain Your other tabs and your other agents’ conversations come back. The text in the Terminals does not.",
    ]);
    app.click("again again");
    let words = given(&mut app);
    let window = app.child.id();
    drop(app);
    assert!(home.helper(window, &words).wait().unwrap().success());
    let mut app = home.window();
    until(|| home.ok(NOW, &["layout"]).matches("tab ").count() == 3);
    let tabs: Vec<String> = home.ok(NOW, &["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).map(|id| id.split(' ').next().unwrap().to_owned()).collect();
    until(|| tabs.iter().any(|id| rows_of(&home.client, id).contains(&format!("resumedcodex{CONVERSATION}"))));
    assert!(!offers(&mut app) && loose.is_dir());
}

/// What the question promises, held against what is there after the press.
#[test]
fn what_is_said_to_come_back_is_there_again_and_what_is_said_not_to_is_not() {
    const CONVERSATION: &str = "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d";
    let home = Home::new();
    let folder = home.client.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("notes.txt"), "Original").unwrap();
    crate::made_up::agent(&home.client.0, "codex");
    let codex = home.client.0.join(".local/bin/codex");
    let opened = |words: &[&str], name: &str, shows: &str| {
        let out = home.command(BEFORE, &[&["open", "--tab", "--"], words].concat()).current_dir(&folder).output().unwrap();
        assert!(out.status.success());
        let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
        home.ok(BEFORE, &["rename", &id, name]);
        until_written(&home.client, &id, shows);
    };
    opened(&[codex.to_str().unwrap(), "resume", CONVERSATION], "Fix login", "resumed codex");
    // An agent that told no way back to its conversation.
    opened(&["sh", "-c", r"printf '\033]7501;state=idle:app=claude-code\033\\all done'; read line"], "Rebase", "all done");
    let mut app = home.window();
    app.ask("resize 1280 800");
    see(&mut app, "\nagain card ");
    let rebase = "Plain The conversation in “Rebase” does not come back by itself.";
    assert_eq!(said(&mut app), [WHERE, rebase, "Plain Your tabs and your other agents’ conversations come back. The text in the Terminals does not."]);
    app.click("again later");
    // A tab of the window's own.
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "\nfile-tab notes.txt");
    app.click("button notice");
    see(&mut app, "\nagain card ");
    assert_eq!(said(&mut app), [
        WHERE,
        rebase,
        "Plain Tabs with files or changes do not come back.",
        "Plain Your other tabs and your other agents’ conversations come back. The text in the Terminals does not.",
    ]);
    app.click("again again");
    let words = given(&mut app);
    let window = app.child.id();
    drop(app);
    assert!(home.helper(window, &words).wait().unwrap().success());
    let mut app = home.window();
    let tabs = || -> Vec<String> { home.ok(NOW, &["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).map(|id| id.split(' ').next().unwrap().to_owned()).collect() };
    let resumed = |id: &String| rows_of(&home.client, id).contains(&format!("resumedcodex{CONVERSATION}"));
    until(|| tabs().len() == 2 && tabs().iter().filter(|id| resumed(id)).count() == 1);
    // The other is a shell in its folder, under its name.
    let shell = tabs().into_iter().find(|id| !resumed(id)).unwrap();
    home.ok(NOW, &["write", &shell, "pwd\r"]);
    until_written(&home.client, &shell, &folder.display().to_string());
    assert!(!rows_of(&home.client, &shell).contains("alldone"));
    until(|| app.scene().contains("Fix login") && app.scene().contains("Rebase"));
    assert!(!app.scene().contains("\nfile-tab ") && !offers(&mut app), "{}", app.scene());
}

/// A chat of Moonship's own, at work in the login that has ended: what was
/// said there, what waits and what was typed and not sent are none of the
/// login's.
#[test]
fn a_chat_comes_back_with_the_words_in_its_field_and_the_message_that_waits() {
    let home = Home::new();
    let host = &home.client;
    install_in(host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    // Asked about its hook and its mod before: no card takes a press.
    std::fs::create_dir_all(host.0.join("state")).unwrap();
    for card in ["claude-hook", "claude-mod-asked"] {
        std::fs::write(host.0.join("state").join(card), "declined\n").unwrap();
    }
    std::fs::create_dir(host.0.join("Orbit")).unwrap();
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display())).unwrap();
    let chat = home.command(BEFORE, &["open", "--tab", "--", home.program.to_str().unwrap(), "chat", "--agent", "claude"]).current_dir(&orbit).output().unwrap();
    let chat = String::from_utf8(chat.stdout).unwrap().trim().to_owned();
    home.ok(BEFORE, &["focus", &chat]);
    let open = || {
        let mut app = home.window();
        app.ask("resize 1280 800");
        app
    };
    let there = |app: &mut App| {
        see(app, "\ntalk-dock queued-");
        until(|| super::talking::written(&app.scene()).as_deref() == Some("half a thought"));
        let scene = app.scene();
        assert!(scene.contains("wait for me") && scene.contains("then run the tests"), "{scene}");
    };
    let sent = |words: &str| std::fs::read_to_string(host.0.join("claude.log")).unwrap().lines().filter(|line| *line == format!("turn {words}")).count();
    let mut app = open();
    see(&mut app, "\nagain card ");
    app.click("again later");
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit wait for me");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| sent("wait for me") == 1);
    app.ask("commit then run the tests");
    press(&mut app, 0x24, super::talking::COMMAND, ["\r"; 3]);
    see(&mut app, "\ntalk-dock queued-");
    app.ask("commit half a thought");
    there(&mut app);
    app.click("button notice");
    see(&mut app, "\nagain card ");
    app.click("again again");
    let words = given(&mut app);
    let window = app.child.id();
    drop(app);
    assert!(home.helper(window, &words).wait().unwrap().success());
    let mut app = open();
    there(&mut app);
    // It is held, and goes at a press.
    see(&mut app, "\ntalk-dock go ");
    assert_eq!((sent("wait for me"), sent("then run the tests")), (1, 0));
    app.click("talk-dock go");
    until(|| sent("then run the tests") == 1);
    see(&mut app, "You said: then run the tests");
}

/// Codex and Pi in a Terminal, as far as this window can tell, each with
/// words in its prompt: Codex tells how its conversation is resumed in the
/// folder it is given, Pi does not.
const TYPED_THERE: [(&str, &str); 2] = [
    ("codex", r#"#!/bin/sh
b64() { printf %s "$1" | base64 | tr -d '\n'; }
"$HOME/.local/bin/osc7577" $$ "$(date +%s)" "argv=$(b64 codex),$(b64 resume),$(b64 "$2")" "cwd=$(b64 "$3")"
printf '\033]7501;state=idle:app=codex\033\\› half a plan\0337\r\n\r\n\033[2m  gpt high\033[22m\0338'
read line
"#),
    ("pi", r#"#!/bin/sh
rule=$(printf '%*s' "$(stty size | cut -d' ' -f2)" '' | sed 's/ /─/g')
printf '\033]7501;state=idle:app=pi\033\\%s\r\n half a list\r\n%s\r\n' "$rule" "$rule"
read line
"#),
];

#[test]
fn words_not_sent_to_codex_and_to_pi_are_named_and_no_conversation_is_promised_whose_folder_is_gone() {
    const CONVERSATION: &str = "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d";
    let home = Home::new();
    crate::made_up::agent(&home.client.0, "codex");
    let bin = home.client.0.join(".local/bin");
    let folder = home.client.0.join("Worked in");
    std::fs::create_dir(&folder).unwrap();
    let [codex, pi] = TYPED_THERE.map(|(name, script)| {
        write_lab_program(&bin.join(name), script);
        home.opened(&[bin.join(name).to_str().unwrap(), "resume", CONVERSATION, folder.to_str().unwrap()])
    });
    until_written(&home.client, &codex, "half a plan");
    until_written(&home.client, &pi, "half a list");
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    let unsent = "Lost What you typed in 2 Terminals and did not send is lost.";
    home.ok(BEFORE, &["rename", &pi, "Shopping"]);
    let shopping = "Plain The conversation in “Shopping” does not come back by itself.";
    // The row says it with what is so now.
    let again = |app: &mut App| {
        app.click("again later");
        app.click("button notice");
        see(app, "\nagain card ");
        said(app)
    };
    let some = "Plain Your tabs and your other agents’ conversations come back. The text in the Terminals does not.";
    until(|| again(&mut app) == [WHERE, unsent, shopping, some]);
    std::fs::remove_dir(&folder).unwrap();
    let none = "Plain The conversations in 2 Terminals do not come back by themselves.";
    until(|| again(&mut app) == [WHERE, unsent, none, BACK]);
}

#[test]
fn what_runs_where_an_agent_has_finished_is_named_by_its_own_name() {
    let home = Home::new();
    let agent = home.client.lab().join("finishes");
    write_lab_program(&agent, "#!/bin/sh\nprintf '\\033]7501;state=done:app=claude-code\\033\\\\'\nread line\n");
    let id = home.opened(&["sh", "-i"]);
    let lives = || home.ok(BEFORE, &["agents"]).contains(&format!("live\t{id}\t"));
    home.ok(BEFORE, &["write", &id, &format!("'{}'\r", agent.display())]);
    until(lives);
    home.ok(BEFORE, &["write", &id, "\r"]);
    until(|| !lives());
    home.ok(BEFORE, &["write", &id, "sleep 600\r"]);
    // What it finished is told of the Terminal still.
    assert!(home.ok(BEFORE, &["status"]).contains("done"));
    std::thread::sleep(Duration::from_millis(300));
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    assert_eq!(said(&mut app), [WHERE, "Busy sleep is still running.", BACK]);
}

/// Nothing of one that sleeps would end or be lost, and it sleeps on in its
/// tab.
#[test]
fn an_agent_asleep_is_not_named_and_sleeps_on() {
    const CONVERSATION: &str = "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d";
    let home = Home::new();
    crate::made_up::agent(&home.client.0, "codex");
    let id = home.opened(&[home.client.0.join(".local/bin/codex").to_str().unwrap(), "resume", CONVERSATION]);
    until_written(&home.client, &id, "resumed codex");
    home.ok(BEFORE, &["rename", &id, "Fix login"]);
    until(|| home.command(BEFORE, &["sleep", &id, "--anyway"]).status().unwrap().success());
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    assert_eq!(said(&mut app), [WHERE, BACK]);
    app.click("again again");
    let words = given(&mut app);
    let window = app.child.id();
    drop(app);
    assert!(home.helper(window, &words).wait().unwrap().success());
    let mut app = home.window();
    until(|| home.ok(NOW, &["status"]).contains("\tasleep\t"));
    assert!(home.ok(NOW, &["layout"]).contains("asleep ") && crate::made_up::started(&home.client.0).lines().count() == 1);
    until(|| app.scene().contains("Fix login"));
    assert!(!offers(&mut app), "{}", app.scene());
}

#[test]
fn a_core_of_another_login_that_holds_nothing_gives_way_without_a_question() {
    let home = Home::new();
    // Tabs of before a restart wait to be brought back.
    let id = home.opened(&["sleep", "600"]);
    home.ok(BEFORE, &["rename", &id, "Waits"]);
    home.ok(BEFORE, &["shutdown"]);
    // A phone, or a command over SSH, begins one where the keychain is
    // locked; nothing is opened in it.
    assert!(!home.ok(BEFORE, &["projects", "list"]).is_empty());
    let before = home.keeper();
    let mut app = home.window();
    see(&mut app, "\npane ");
    until(|| app.scene().contains("Waits"));
    assert!(!runs(before));
    assert!(home.keeper() != before);
    std::thread::sleep(Duration::from_millis(400));
    assert!(!offers(&mut app), "{}", app.scene());
}

#[test]
fn edits_that_are_not_saved_are_saved_first_and_then_it_starts_again() {
    let home = Home::new();
    let folder = home.client.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("notes.txt"), "Original").unwrap();
    let opened = home.command(BEFORE, &["open", "--tab", "--", "cat"]).current_dir(&folder).output().unwrap();
    assert!(opened.status.success());
    let mut app = home.window();
    app.ask("resize 1280 800");
    see(&mut app, "\nagain card ");
    app.click("again later");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    until(|| app.scene().contains("files-lines "));
    app.ask("select-all");
    app.ask("commit Ready");
    app.click("button notice");
    see(&mut app, "\nagain card ");
    let blocked = "Failed Save edits and finish drafts first.";
    assert_eq!(said(&mut app)[..2], [WHERE, blocked]);
    assert!(app.scene().lines().any(|line| line.starts_with("again again ") && line.ends_with(" off")), "{}", app.scene());
    send_key(&mut app, 0x24, 0);
    assert_eq!(app.ask("relaunched").trim(), "ok");
    app.click("again later");
    app.click("file save");
    until(|| std::fs::read_to_string(folder.join("notes.txt")).unwrap() == "Ready");
    // The window knows it too: a file being saved keeps every press.
    until(|| app.scene().contains("files-lines 1 1 1 false"));
    app.click("button notice");
    see(&mut app, "\nagain card ");
    // An open file has a tab of the window's own, which ends with it.
    assert_eq!(said(&mut app), [
        WHERE,
        "Busy cat is still running.",
        "Plain Tabs with files or changes do not come back.",
        "Plain Your other tabs come back. The text in the Terminals does not.",
    ]);
    app.click("again again");
    assert!(!given(&mut app).is_empty());
}

/// An MCP server written in Settings and not added is the window's alone, as
/// what is typed in a file is.
#[test]
fn a_server_half_written_is_finished_first() {
    let home = Home::new();
    home.opened(&["sh", "-i"]);
    let mut app = home.window();
    app.ask("resize 1280 800");
    see(&mut app, "\nagain card ");
    app.click("again later");
    app.ask("settings mcp-servers");
    see(&mut app, "\nmcp-button first-add ");
    app.click("mcp-button first-add");
    see(&mut app, " form\n");
    app.ask("commit /nowhere/notes-server");
    until(|| app.scene().lines().any(|line| line.starts_with("mcp-field name ") && line.ends_with(" | notes")));
    app.ask("command 7");
    until(|| !app.scene().contains("\nmcp-sheet "));
    app.click("button notice");
    see(&mut app, "\nagain card ");
    assert_eq!(said(&mut app)[..2], [WHERE, "Failed Save edits and finish drafts first."]);
}

#[test]
fn what_began_since_the_question_is_said_before_it_ends() {
    let home = Home::new();
    let id = home.opened(&["sh", "-i"]);
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    assert_eq!(said(&mut app), [WHERE, BACK]);
    home.ok(BEFORE, &["write", &id, "printf 'be%s' gun; exec sleep 600\r"]);
    until_written(&home.client, &id, "begun");
    std::thread::sleep(Duration::from_millis(300));
    app.click("again again");
    see(&mut app, "sleep is still running.");
    assert_eq!(app.ask("relaunched").trim(), "ok");
    app.click("again again");
    assert!(!given(&mut app).is_empty());
}

#[test]
fn a_core_that_does_not_end_is_left_and_the_app_opens_all_the_same() {
    let home = Home::new();
    home.opened(&["sleep", "600"]);
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    app.click("again again");
    let words = given(&mut app);
    let (window, keeper) = (app.child.id(), home.keeper());
    drop(app);
    // One killed before it did anything leaves all as it was.
    let mut waits = Command::new("sleep").arg("600").spawn().unwrap();
    let mut killed = home.helper(waits.id(), &words);
    std::thread::sleep(Duration::from_millis(200));
    killed.kill().unwrap();
    killed.wait().unwrap();
    waits.kill().unwrap();
    waits.wait().unwrap();
    assert!(runs(keeper) && home.openings().is_empty());
    // Held, it answers nobody and ends for nobody.
    signal(keeper, "-STOP");
    let began = Instant::now();
    let helper = home.helper(window, &words).wait();
    let opened = home.openings();
    signal(keeper, "-CONT");
    assert!(helper.unwrap().success(), "after {:?}", began.elapsed());
    assert_eq!(opened, ["keeper runs", &home.bundle().display().to_string()]);
    until(|| !runs(keeper));
    // What it was told is done late, and the tabs wait all the same. That
    // it failed is no news once there is another.
    let mut app = home.window();
    until(|| home.ok(NOW, &["layout"]).matches("tab ").count() == 1);
    std::thread::sleep(Duration::from_millis(400));
    assert!(!app.scene().contains("\nagain card "), "{}", app.scene());
}

#[test]
fn a_try_that_failed_is_told_once_with_the_question() {
    let home = Home::new();
    home.opened(&["sleep", "600"]);
    std::fs::write(home.client.0.join("r/not-again"), "Moonship did not stop").unwrap();
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    assert_eq!(said(&mut app), [WHERE, "Failed The last try failed: Moonship’s background program did not end.", "Busy sleep is still running.", BACK]);
    drop(app);
    let mut app = home.window();
    see(&mut app, "\nagain card ");
    assert_eq!(said(&mut app), [WHERE, "Busy sleep is still running.", BACK]);
}

#[test]
fn no_core_begins_in_a_login_that_has_ended() {
    let home = Home::new();
    let ended = format!("{BEFORE} ended");
    let out = home.command(&ended, &["open", "--", "true"]).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("this login has ended: open Moonship again"), "{out:?}");
    assert!(!home.client.0.join("r/keeper.pid").exists());
    // One that runs still answers there.
    home.opened(&["sleep", "600"]);
    assert!(home.ok(&ended, &["layout"]).contains("tab "));
}

/// A command of the computer here, of the login `login`, with the stand-in
/// for ssh on its PATH.
fn here(pair: &Pair, login: &str, args: &[&str]) -> Command {
    let mut command = pair.here.command(args);
    command.env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).env("ORIGIN", "client").env("MOONSHIP_TEST_LOGIN", login);
    command
}

fn state(pair: &Pair) -> String {
    pair.here.ok(&["bridge", "status", "studio"])
}

/// The processes ssh ran as, each a try to connect.
fn tries(pair: &Pair) -> Vec<u32> {
    std::fs::read_to_string(pair.here.0.join("connections")).unwrap_or_default().lines().map(|pid| pid.parse().unwrap()).collect()
}

/// A link of the login `login`: the pair's own, begun anew there.
fn linked(login: &str) -> Pair {
    let pair = Pair::new();
    pair.run(&["bridge", "disconnect", "studio"]);
    assert!(here(&pair, login, &["bridge", "connect", "studio"]).output().unwrap().status.success());
    pair
}

/// Ends the connection of a link whose login has ended, and waits until the
/// link has ended too, and says why.
#[track_caller]
fn left_behind(pair: &Pair) -> usize {
    signal(*tries(pair).last().unwrap(), "-KILL");
    until(|| state(pair).contains("offline") && state(pair).contains("the login it was connected in has ended"));
    let tried = tries(pair).len();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(tries(pair).len(), tried, "it goes on trying in a login that has ended");
    tried
}

#[test]
fn a_link_ends_with_the_login_it_was_connected_in_and_the_next_window_connects_it_again() {
    let ended = format!("{BEFORE} ended");
    let pair = linked(&ended);
    // What is connected stays so for as long as it lasts.
    assert!(state(&pair).contains("online"));
    let tried = left_behind(&pair);
    let mut app = App::launch(&mut here(&pair, NOW, &["app", "--control"]));
    until(|| state(&pair).contains("online"));
    assert_eq!(tries(&pair).len(), tried + 1);
    until(|| app.scene().lines().any(|line| line.starts_with("computer studio ") && line.contains(" online")));
    drop(app);
    // Another window finds it there, and one the person disconnected stays
    // so, though its login has ended since.
    let app = App::launch(&mut here(&pair, NOW, &["app", "--control"]));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(tries(&pair).len(), tried + 1);
    drop(app);
    pair.run(&["bridge", "disconnect", "studio"]);
    assert!(here(&pair, &ended, &["bridge", "connect", "studio"]).output().unwrap().status.success());
    let tried = left_behind(&pair);
    pair.run(&["bridge", "disconnect", "studio"]);
    let mut app = App::launch(&mut here(&pair, NOW, &["app", "--control"]));
    until(|| app.scene().contains("computer studio "));
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(tries(&pair).len(), tried);
    assert!(state(&pair).contains("offline"));
}

#[test]
fn a_link_connected_again_goes_on_trying_until_the_network_of_the_new_login_is_there() {
    let pair = linked(&format!("{BEFORE} ended"));
    left_behind(&pair);
    let ssh = pair.here.0.join("ssh");
    let works = std::fs::read(&ssh).unwrap();
    let put = |script: &[u8]| {
        let new = pair.here.0.join("ssh.new");
        std::fs::write(&new, script).unwrap();
        crate::stand_ins::ready_to_run(&new);
        std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::rename(&new, &ssh).unwrap();
    };
    put(b"#!/bin/sh\necho 'ssh: Could not resolve hostname studio' >&2\nexit 255\n");
    let _app = App::launch(&mut here(&pair, NOW, &["app", "--control"]));
    until(|| state(&pair).contains("retrying"));
    put(&works);
    until(|| state(&pair).contains("online"));
}

/// Who holds a link is told by the system on a Mac alone, where alone a
/// login's end takes a program's account away.
#[cfg(target_os = "macos")]
#[test]
fn a_link_that_runs_in_another_login_is_begun_anew_in_the_windows() {
    let pair = linked(BEFORE);
    let first = *tries(&pair).last().unwrap();
    let tried = tries(&pair).len();
    // A window of its own login leaves it be, and so does a command.
    let app = App::launch(&mut here(&pair, BEFORE, &["app", "--control"]));
    std::thread::sleep(Duration::from_millis(600));
    drop(app);
    assert_eq!(tries(&pair).len(), tried);
    let mut app = App::launch(&mut here(&pair, NOW, &["app", "--control"]));
    until(|| tries(&pair).len() == tried + 1 && state(&pair).contains("online"));
    until(|| !runs(first));
    until(|| app.scene().lines().any(|line| line.starts_with("computer studio ") && line.contains(" online")));
    drop(app);
    // Connected by a command of this login too, not waited for in vain.
    pair.run(&["bridge", "disconnect", "studio"]);
    assert!(here(&pair, BEFORE, &["bridge", "connect", "studio"]).output().unwrap().status.success());
    let second = *tries(&pair).last().unwrap();
    assert!(here(&pair, NOW, &["bridge", "connect", "studio"]).output().unwrap().status.success());
    until(|| !runs(second));
    assert_eq!(tries(&pair).len(), tried + 3);
}

/// The server a person's Codex share, begun in the login that has ended as
/// from a Terminal there. A Mac tells nothing of the environment of the
/// system's own programs, as this stand-in is one: elsewhere alone a test
/// says of which login it is.
#[cfg(target_os = "linux")]
struct Shared {
    home: Home,
}

#[cfg(target_os = "linux")]
impl Shared {
    const ID: &str = "01a2a4a8-428e-7a52-916b-710767ec0d72";

    fn new() -> Self {
        let home = Home::new();
        let bin = home.client.0.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        write_lab_program(&bin.join("codex"), include_str!("../chat/shared.pl"));
        let shared = Self { home };
        let begun = shared.codex(&["app-server", "daemon", "start"]).output().unwrap();
        assert!(begun.status.success(), "{begun:?}");
        until(|| std::fs::read_to_string(shared.file("stand-in-server.pid")).is_ok_and(|pid| !pid.is_empty()));
        shared
    }

    /// Codex as a Terminal of the login that has ended runs it.
    fn codex(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.home.client.0.join(".local/bin/codex"));
        let like = self.home.command(BEFORE, &[]);
        for (name, value) in like.get_envs() {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        command.args(args).env("MOONSHIP_TERMINAL", "7").env("MOONSHIP_EXE", &self.home.program);
        command
    }

    fn file(&self, name: &str) -> PathBuf {
        self.home.client.0.join(".codex").join(name)
    }

    /// The process of the server that runs.
    fn pid(&self) -> u32 {
        std::fs::read_to_string(self.file("stand-in-server.pid")).unwrap().parse().unwrap()
    }

    /// Says `words` in a new conversation at the server.
    fn begins(&self, words: &str) {
        std::fs::write(self.file("begin.new"), format!("{}\n{}\n{words}", self.home.client.0.display(), Self::ID)).unwrap();
        std::fs::rename(self.file("begin.new"), self.file("stand-in-begin")).unwrap();
        until(|| self.kept().contains(Self::ID));
    }

    /// The conversations, as the server keeps them.
    fn kept(&self) -> String {
        std::fs::read_to_string(self.file("stand-in-threads.json")).unwrap_or_default()
    }

    /// The commands of Codex's own that were run for its server.
    fn commands(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.home.client.0.join("codex.log")).unwrap_or_default();
        log.lines().filter_map(|line| line.strip_prefix("argv app-server daemon ").or(line.strip_prefix("forced"))).map(str::to_owned).collect()
    }

    /// The window, opened from the shell of a project, which looks at the
    /// server every tenth of a second, and gives Codex's command `ends`
    /// milliseconds.
    fn window(&self, ends: u32) -> App {
        let mut app = self.home.command(NOW, &["app", "--control"]);
        app.env("STRIPE_KEY", "of-notes").env("MOONSHIP_PROJECT_VARIABLES", "STRIPE_KEY").env("MOONSHIP_TEST_CODEX_LOGIN_MS", format!("100 {ends}"));
        App::launch(&mut app)
    }
}

#[cfg(target_os = "linux")]
#[test]
fn codexs_server_of_another_login_is_begun_anew_once_nothing_is_at_work_there() {
    for (at_work, then) in [("slow words", "stand-in-end"), ("hello", "")] {
        let shared = Shared::new();
        shared.begins(at_work);
        let before = shared.pid();
        let mut app = shared.window(5000);
        if !then.is_empty() {
            std::thread::sleep(Duration::from_millis(700));
            assert_eq!((shared.pid(), shared.commands()), (before, vec!["start".to_owned()]), "a turn runs there");
            std::fs::write(shared.file(then), "").unwrap();
        }
        until(|| shared.commands().len() == 2 && shared.pid() != before);
        assert_eq!(shared.commands(), ["start", "restart"]);
        assert!(!runs(before) && shared.kept().contains(r#""status":"completed""#));
        // What a Terminal gave the first of Moonship, the second has too;
        // and it is of the window's login, where it stays.
        let environment = std::fs::read(format!("/proc/{}/environ", shared.pid())).unwrap();
        let given: Vec<_> = environment.split(|&byte| byte == 0).map(String::from_utf8_lossy).collect();
        for wanted in ["MOONSHIP_TERMINAL=7", &format!("MOONSHIP_EXE={}", shared.home.program.display()), "MOONSHIP_TEST_LOGIN=2"] {
            assert!(given.iter().any(|pair| pair == wanted), "{wanted}: {given:?}");
        }
        assert!(given.iter().any(|pair| pair.starts_with("PATH=") && pair.ends_with(&format!(":{}", shared.home.program.parent().unwrap().display()))), "{given:?}");
        // It runs the commands of every project's Codex: nothing of the one
        // the window was opened from goes there.
        assert!(!given.iter().any(|pair| pair.starts_with("STRIPE_KEY=") || pair.starts_with("MOONSHIP_PROJECT_VARIABLES=")), "{given:?}");
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(shared.commands().len(), 2);
        assert_eq!(app.ask("relaunched").trim(), "ok");
    }
    // A command left running in a conversation is work too.
    let shared = Shared::new();
    shared.begins("behind npm run dev");
    until(|| shared.kept().contains(r#""status":"completed""#));
    let before = shared.pid();
    let _app = shared.window(5000);
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!((shared.pid(), shared.commands()), (before, vec!["start".to_owned()]));
}

#[cfg(target_os = "linux")]
#[test]
fn a_turn_that_begins_just_as_codexs_server_is_begun_anew_goes_on_to_its_end() {
    let shared = Shared::new();
    shared.begins("hello");
    until(|| shared.kept().contains(r#""status":"completed""#));
    let before = shared.pid();
    // Codex's own command would cut it after four seconds.
    std::fs::write(shared.home.client.0.join("codex-forces"), "4").unwrap();
    std::fs::write(shared.home.client.0.join("codex-turns"), format!("{}\nslow words", Shared::ID)).unwrap();
    let _app = shared.window(2000);
    until(|| shared.commands().len() == 2);
    std::thread::sleep(Duration::from_millis(5000));
    assert_eq!((shared.pid(), shared.commands()), (before, vec!["start".to_owned(), "restart".to_owned()]));
    // The first that starts the next takes too long, and is cut.
    let slow = shared.home.client.0.join("codex-slow");
    std::fs::write(&slow, "").unwrap();
    std::fs::write(shared.file("stand-in-end"), "").unwrap();
    until(|| shared.commands().len() == 3);
    std::fs::remove_file(slow).unwrap();
    until(|| shared.pid() != before && runs(shared.pid()));
    let commands = shared.commands();
    assert!(commands[..2] == ["start", "restart"] && commands[2..].iter().all(|what| what == "start"), "{commands:?}");
    let kept = shared.kept();
    assert!(kept.matches(r#""status":"completed""#).count() >= 2 && !kept.contains("interrupted"), "{kept}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_server_of_codexs_that_was_never_told_to_end_is_begun_anew_all_the_same() {
    let shared = Shared::new();
    shared.begins("hello");
    until(|| shared.kept().contains(r#""status":"completed""#));
    let before = shared.pid();
    // The command is cut before it comes to that.
    let late = shared.home.client.0.join("codex-tells-late");
    std::fs::write(&late, "30").unwrap();
    let _app = shared.window(1000);
    until(|| shared.commands().len() == 2);
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!((shared.pid(), shared.commands().len()), (before, 2));
    std::fs::remove_file(late).unwrap();
    until(|| shared.pid() != before && runs(shared.pid()));
    assert!(!runs(before) && shared.commands()[..3] == ["start", "restart", "restart"], "{:?}", shared.commands());
}

#[cfg(target_os = "linux")]
#[test]
fn a_codex_that_is_brought_back_finds_the_server_of_the_windows_login() {
    let shared = Shared::new();
    shared.begins("hello");
    let codex = shared.home.client.0.join(".local/bin/codex");
    let id = shared.home.opened(&[codex.to_str().unwrap(), "resume", Shared::ID]);
    until_written(&shared.home.client, &id, &format!("resumed {}", Shared::ID));
    // The computer's own login ended with all of its Terminals.
    shared.home.ok(BEFORE, &["shutdown"]);
    let _app = shared.window(5000);
    let resumed = format!("argv resume {}", Shared::ID);
    let log = || std::fs::read_to_string(shared.home.client.0.join("codex.log")).unwrap();
    until(|| log().matches(&resumed).count() == 2);
    let log = log();
    assert!(log.rfind("argv app-server daemon restart").unwrap() < log.rfind(&resumed).unwrap(), "{log}");
}
