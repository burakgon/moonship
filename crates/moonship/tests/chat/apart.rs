//! A project's variables stay with their project, wherever its agents run
//! their commands: those of a Codex run at the server in the background that
//! every Codex of a person shares, in the environment of whoever started
//! that. `shared.pl` stands in for Codex, its program and its server.
use super::claude::send;
use super::doors::{back, codex, lab, message, told};
use super::own::{chat, log, program, stand_in};
use super::*;

/// Two projects of one person, whose Codex trusts both: the folder of each,
/// and its id.
fn two_projects(ms: &Moonship) -> [(String, String); 2] {
    let made = ["orbit", "notes"].map(|name| {
        let folder = ms.dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let root = folder.canonicalize().unwrap().display().to_string();
        let added = ms.ok(&["projects", "add", &root]);
        let row = added.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""folder":"{root}""#))).unwrap_or_else(|| panic!("{added}"));
        (root, row.split('"').next().unwrap().to_owned())
    });
    let trusted: String = made.iter().map(|(root, _)| format!("[projects.{root:?}]\ntrust_level = \"trusted\"\n")).collect();
    std::fs::create_dir_all(ms.dir.join("home/.codex")).unwrap();
    std::fs::write(ms.dir.join("home/.codex/config.toml"), trusted).unwrap();
    made
}

/// Changes the variables of the project in `root`, each as the command has
/// it: `NAME=value`, or `NAME` alone to take one away. The lab keeps its
/// files elsewhere than a person's Moonship does, and tells no Terminal
/// where: a chat finds them at the usual place.
fn variables(ms: &Moonship, root: &str, all: &[&str]) {
    for one in all {
        ms.ok(&["projects", "settings", root, "variable", one]);
    }
    let usual = ms.dir.join("home/.local/state/moonship");
    std::fs::create_dir_all(&usual).unwrap();
    std::fs::copy(ms.dir.join("state/restore.projects.settings"), usual.join("restore.projects.settings")).unwrap();
}

/// The `n`th line of the stand-in's log that begins with `begun`.
fn nth(ms: &Moonship, begun: &str, n: usize) -> String {
    let deadline = patience();
    loop {
        if let Some(line) = log(ms).lines().filter(|line| line.starts_with(begun)).nth(n - 1) {
            return line.to_owned();
        }
        assert!(Instant::now() < deadline, "no {begun}:\n{}", log(ms));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Codex's server as a person starts it by hand in a Terminal of Notes:
/// what it has of that project, one name of which is another since.
fn started_in_notes(ms: &Moonship) {
    let mut start = ms.command_from(&ms.dir.join("bin/codex"), &["app-server", "daemon", "start"]);
    for name in ["DATABASE_URL", "OLD_KEY", "STRIPE_KEY"] {
        start.env(name, "of-notes");
    }
    let up = start.env("MOONSHIP_PROJECT_VARIABLES", "DATABASE_URL,OLD_KEY,STRIPE_KEY").output().unwrap();
    assert!(up.status.success(), "{up:?}");
}

/// Whether the system tells what is in the environment of its own programs,
/// as this stand-in is one: Linux does, and a Mac only where its System
/// Integrity Protection is off.
fn tells() -> bool {
    static TELLS: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        let protection = || Command::new("/usr/bin/csrutil").arg("status").output().unwrap().stdout;
        !cfg!(target_os = "macos") || String::from_utf8(protection()).unwrap().contains("status: disabled")
    });
    *TELLS
}

/// Where it does not, every name of another project's goes.
fn on(told: &'static str, kept: &'static str) -> &'static str {
    if tells() { told } else { kept }
}

/// The names that the server started in Notes has, for a program in Orbit.
fn theirs() -> &'static str {
    on(r#""DATABASE_URL","MOONSHIP_PROJECT_VARIABLES","OLD_KEY","STRIPE_KEY""#, r#""DATABASE_URL","STRIPE_KEY""#)
}

/// The words by which Codex's program goes without `names` at the server it
/// shares.
fn without(names: &str) -> String {
    format!("--remote unix:// -c shell_environment_policy.exclude=[{names}]")
}

/// Two projects whose variables have a name in common, at the server that
/// one of them started: Orbit's folder and id, and Notes'.
fn beside_notes(ms: &Moonship) -> [(String, String); 2] {
    stand_in(ms);
    let [orbit, notes] = two_projects(ms);
    variables(ms, &orbit.0, &["API_URL=of-orbit", "DATABASE_URL=of-orbit"]);
    variables(ms, &notes.0, &["DATABASE_URL=of-notes", "STRIPE_KEY=of-notes"]);
    started_in_notes(ms);
    [orbit, notes]
}

/// What a program in Orbit has of that project.
const ORBITS: &str = "API_URL=of-orbit DATABASE_URL=of-orbit";

/// A Terminal of `words` in `folder`, opened by a shell with `with`.
pub(super) fn open(ms: &Moonship, folder: &str, words: &[&str], with: &[(&str, &str)]) -> String {
    let out = ms.command(&[&["open", "--"], words].concat()).current_dir(folder).envs(with.iter().copied()).output().unwrap();
    assert!(out.status.success(), "{words:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Codex's own program in Terminal `id`: the words it was started with, and
/// which of a test's variables it has.
pub(super) fn began(ms: &Moonship, id: &str) -> (String, String) {
    ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.contains("Stand-in Codex in a terminal")));
    let log = log(ms);
    let last = |of: &str| log.lines().rev().find_map(|line| line.strip_prefix(of)).unwrap().trim().to_owned();
    (last("argv"), last("holds"))
}

/// The commands of every Codex of a person run in the environment of one
/// server, whoever started it: what it has of another project is left out
/// of a conversation by its name, and its own is said to it.
#[test]
fn a_chat_with_codex_goes_without_what_its_server_has_of_another_project() {
    let ms = agents();
    let [orbit, notes] = beside_notes(&ms);
    ms.ok(&["projects", "share", &orbit.1, "Own", "--agent", "chat:codex", "--task", "hello"]);
    let own = nth(&ms, "thread/start ", 1);
    let without = on(r#""OLD_KEY","STRIPE_KEY""#, r#""STRIPE_KEY""#);
    assert!(own.ends_with(&format!(r#" config={{"shell_environment_policy.exclude":[{without}],"shell_environment_policy.set.API_URL":"of-orbit","shell_environment_policy.set.DATABASE_URL":"of-orbit","shell_environment_policy.set.MOONSHIP_PROJECT_VARIABLES":"API_URL,DATABASE_URL"}}"#)), "{own}");
    ms.ok(&["projects", "share", &notes.1, "Its Own", "--agent", "chat:codex", "--task", "hello"]);
    let own = nth(&ms, "thread/start ", 2);
    let without = on("OLD_KEY", "API_URL");
    assert!(own.ends_with(&format!(r#" config={{"shell_environment_policy.exclude":["{without}"],"shell_environment_policy.set.DATABASE_URL":"of-notes","shell_environment_policy.set.MOONSHIP_PROJECT_VARIABLES":"DATABASE_URL,STRIPE_KEY","shell_environment_policy.set.STRIPE_KEY":"of-notes"}}"#)), "{own}");
    // In a folder of no project there is nothing of its own to say.
    let (_, mut client, _) = chat(&ms, &[]);
    send(&mut client, "hello");
    let own = nth(&ms, "thread/start ", 3);
    let without = on(r#""DATABASE_URL","MOONSHIP_PROJECT_VARIABLES","OLD_KEY","STRIPE_KEY""#, r#""API_URL","DATABASE_URL","STRIPE_KEY""#);
    assert!(own.ends_with(&format!(r#" config={{"shell_environment_policy.exclude":[{without}]}}"#)), "{own}");
}

/// The server goes on for the Codex of every other folder, long after the
/// chat that started it.
#[test]
fn the_server_a_chat_starts_has_none_of_its_projects_variables() {
    let ms = agents();
    stand_in(&ms);
    let [orbit, _] = two_projects(&ms);
    variables(&ms, &orbit.0, &["API_URL=of-orbit", "STRIPE_KEY=of-orbit"]);
    ms.ok(&["projects", "share", &orbit.1, "Own", "--agent", "chat:codex", "--task", "hello"]);
    let own = nth(&ms, "thread/start ", 1);
    assert!(own.contains(r#" config={"shell_environment_policy.set.API_URL":"of-orbit","#) && own.ends_with(r#""shell_environment_policy.set.STRIPE_KEY":"of-orbit"}"#), "{own}");
    let started = log(&ms);
    let holds: Vec<&str> = started.lines().filter(|line| line.starts_with("holds")).collect();
    assert!(!holds.is_empty() && holds.iter().all(|line| line.trim() == "holds"), "{holds:?}");
}

/// A Codex that takes no settings for one conversation would run its
/// commands with another project's variables: no word goes to it. What it
/// says of them is shown, and kept, without a value.
#[test]
fn a_chat_begins_nothing_at_a_codex_that_would_not_leave_another_projects_variables_out() {
    let ms = agents();
    let [orbit, _] = beside_notes(&ms);
    std::fs::write(ms.dir.join("home/codex-no-config"), "").unwrap();
    let id = ms.ok(&["projects", "share", &orbit.1, "Own", "--agent", "chat:codex", "--task", "hello"]);
    let id = number(&id, "terminal").unwrap_or_else(|| panic!("{id}")).to_string();
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":100}"#);
    let why = "Codex did not take it: Invalid request: unknown field `config`";
    let mut said = first.join("\n");
    if !said.contains(why) {
        said += &client.until(|line| line.contains(why)).join("\n");
    }
    assert!(said.contains(r#""state":"failed""#) && said.contains("shell_environment_policy.set.API_URL") && !said.contains("of-orbit"), "{said}");
    let log = log(&ms);
    assert!(log.matches("thread/start ").count() == 1 && !log.contains("turn/start "), "{log}");
}

/// Codex's own program in a Terminal of Moonship's: begun by it, or by its
/// word in a shell, also for a conversation of before or a copy of one. A
/// command line is no secret on this computer: it says names alone.
#[test]
fn codex_in_a_terminal_goes_without_what_its_server_has_of_another_project_and_says_no_value() {
    let ms = agents();
    let [orbit, notes] = beside_notes(&ms);
    let shared = |of: &(String, String), name: &str| {
        let opened = ms.ok(&["projects", "share", &of.1, name, "--agent", "codex"]);
        number(&opened, "terminal").unwrap_or_else(|| panic!("{opened}")).to_string()
    };
    assert_eq!(began(&ms, &shared(&orbit, "Own")), (without(theirs()), String::new()));
    // One name of it is no variable of Notes' any more.
    let old = on(r#""MOONSHIP_PROJECT_VARIABLES","OLD_KEY""#, r#""API_URL","DATABASE_URL""#);
    assert_eq!(began(&ms, &shared(&notes, "Its Own")), (without(old), String::new()));
    let id = "0197a4c2-0000-7000-8000-000000000000";
    for words in [&["codex"][..], &["codex", "resume", id], &["codex", "fork", id], &["codex", "-m", "gpt-6-mini", "hello"]] {
        let words_there = format!("{} {}", without(theirs()), words[1..].join(" "));
        assert_eq!(began(&ms, &open(&ms, &orbit.0, words, &[])), (words_there.trim().to_owned(), String::new()), "{words:?}");
    }
    // Its own shell's stay with the program, which gives them to nobody.
    assert_eq!(began(&ms, &open(&ms, &orbit.0, &["codex"], &[("OF_THE_SHELL", "of-the-shell")])).1, "OF_THE_SHELL=of-the-shell");
    let log = log(&ms);
    assert!(!log.lines().any(|line| line.starts_with("argv") && line.contains("of-")), "{log}");
}

/// The server that Codex starts goes on for the person's other projects; one
/// that starts none runs its commands itself.
#[test]
fn a_server_that_codex_starts_from_a_terminal_has_none_of_its_projects_variables() {
    let ms = agents();
    stand_in(&ms);
    let [orbit, _] = two_projects(&ms);
    variables(&ms, &orbit.0, &["API_URL=of-orbit", "DATABASE_URL=of-orbit"]);
    let settings = ms.dir.join("home/.codex/config.toml");
    let trusted = std::fs::read_to_string(&settings).unwrap();
    let of = |version: &str, features: &str, words: &[&str]| {
        told(&ms, "codex-version", version);
        std::fs::write(&settings, format!("{trusted}[features]\n{features}\n")).unwrap();
        // Its file is another, as with an update: the version is asked anew.
        stand_in(&ms);
        let id = open(&ms, &orbit.0, &[&["codex"], words].concat(), &[]);
        let began = began(&ms, &id);
        ms.ok(&["close", &id]);
        began
    };
    let none = (String::new(), String::new());
    assert_eq!(of("0.179.0", "", &[]), none);
    assert_eq!(of("0.160.0", "", &[]), none);
    assert_eq!(of("0.159.0", "", &[]).1, ORBITS);
    assert_eq!(of("0.159.0", "daemon_auto_start = true", &[]), none);
    assert_eq!(of("0.179.0", "daemon_auto_start = false", &[]), (String::new(), ORBITS.to_owned()));
    let off = ["-c", "features.daemon_auto_start=false"];
    assert_eq!(of("0.179.0", "", &off), (off.join(" "), ORBITS.to_owned()));
}

/// What a person says to Codex may give it a server of its own: its commands
/// have what its Terminal has.
#[test]
fn a_codex_with_a_server_of_its_own_keeps_its_projects_variables() {
    let ms = agents();
    let [orbit, _] = beside_notes(&ms);
    for words in [&["--no-daemon"][..], &["-c", "model_provider=mine"], &["--profile", "deep"], &["exec", "hello"], &["resume", "--no-daemon", "x"]] {
        assert_eq!(began(&ms, &open(&ms, &orbit.0, &[&["codex"], words].concat(), &[])), (words.join(" "), ORBITS.to_owned()), "{words:?}");
    }
    // So does Moonship's own tab with its tools.
    let exe = ms.dir.join("moonship");
    let (words, holds) = began(&ms, &open(&ms, &orbit.0, &[exe.to_str().unwrap(), "agent", "codex"], &[]));
    assert!(words.starts_with("--no-daemon") && holds == ORBITS, "{words}: {holds}");
}

/// Where a Codex takes no word of what to leave out at the server it shares,
/// its commands run in its Terminal's own environment instead.
#[test]
fn a_codex_that_cannot_go_without_another_projects_variables_has_a_server_of_its_own() {
    let ms = agents();
    let [orbit, _] = beside_notes(&ms);
    let of = |words: &[&str]| began(&ms, &open(&ms, &orbit.0, &[&["codex"], words].concat(), &[]));
    assert_eq!(of(&["--add-dir", "/x"]), ("--no-daemon --add-dir /x".to_owned(), ORBITS.to_owned()));
    // Nor can one whose server is too busy to tell the person's settings.
    told(&ms, "codex-hello-late", "60");
    assert_eq!(of(&["resume", "x"]), ("--no-daemon resume x".to_owned(), ORBITS.to_owned()));
    std::fs::remove_file(ms.dir.join("home/codex-hello-late")).unwrap();
    told(&ms, "codex-version", "0.163.0");
    stand_in(&ms);
    assert_eq!(of(&["resume", "y"]), ("--no-daemon resume y".to_owned(), ORBITS.to_owned()));
}

/// What the person says in Codex's own settings holds as well: of a list,
/// Codex takes the last one said, whole.
#[test]
fn what_a_person_has_codex_leave_out_is_left_out_beside_another_projects_variables() {
    let ms = agents();
    let [orbit, _] = beside_notes(&ms);
    told(&ms, "codex-policy", r#"{"exclude":["AWS_*"],"set":{"API_URL":"of-the-person"}}"#);
    assert_eq!(began(&ms, &open(&ms, &orbit.0, &["codex"], &[])), (without(&format!(r#""AWS_*",{}"#, theirs())), String::new()));
    ms.ok(&["projects", "share", &orbit.1, "Own", "--agent", "chat:codex", "--task", "hello"]);
    let own = nth(&ms, "thread/start ", 1);
    let names = on(r#""AWS_*","OLD_KEY","STRIPE_KEY""#, r#""AWS_*","STRIPE_KEY""#);
    assert!(own.contains(&format!(r#""shell_environment_policy.exclude":[{names}],"shell_environment_policy.set.DATABASE_URL":"of-orbit""#)) && !own.contains("set.API_URL"), "{own}");
    // The newer way to say it takes none of the other beside it.
    told(&ms, "codex-policy", r#"{"filters":{"AWS_*":"exclude"}}"#);
    let filters: Vec<String> = theirs().split(',').map(|name| format!("-c shell_environment_policy.filters.{}=\"exclude\"", name.trim_matches('"'))).collect();
    assert_eq!(began(&ms, &open(&ms, &orbit.0, &["codex"], &[])).0, format!("--remote unix:// {}", filters.join(" ")));
}

/// Each home of a person's Codex has a server of its own.
#[test]
fn a_codex_in_another_home_is_told_of_the_server_there_alone() {
    let ms = agents();
    let [orbit, _] = beside_notes(&ms);
    let work = ms.dir.join("work");
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/profiles"), format!("[codex@work]\nname = Work\nhome = {}\n", work.display())).unwrap();
    let of = || {
        let id = open(&ms, &orbit.0, &["codex@work"], &[]);
        let began = began(&ms, &id);
        ms.ok(&["close", &id]);
        began
    };
    assert_eq!(of(), (String::new(), String::new()));
    let up = ms.command_from(&ms.dir.join("bin/codex"), &["app-server", "daemon", "start"]).env("CODEX_HOME", &work).env("STRIPE_KEY", "of-notes").output().unwrap();
    assert!(up.status.success(), "{up:?}");
    let names = on(r#""STRIPE_KEY""#, r#""DATABASE_URL","STRIPE_KEY""#);
    assert_eq!(of(), (without(names), String::new()));
}

/// A chat's conversation goes on in Codex's own program there: what that
/// begins anew goes without the other project's as well.
#[test]
fn a_chat_with_codex_shows_its_terminal_without_what_its_server_has_of_another_project() {
    let ms = agents();
    let [orbit, _] = beside_notes(&ms);
    let words: Vec<String> = program(&ms, &[]);
    let id = open(&ms, &orbit.0, &words.iter().map(String::as_str).collect::<Vec<_>>(), &[]);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":100}"#);
    send(&mut client, "hello");
    let thread = nth(&ms, "turn/start ", 1).split(' ').nth(1).unwrap().to_owned();
    client.until(|line| line.contains("You said: hello"));
    let to = |client: &mut Client, form: &str| {
        let answer = client.ask(&format!(r#"{{"do":"form","form":"{form}"}}"#));
        assert!(answer.contains(r#""ok":true"#), "{answer}");
    };
    to(&mut client, "terminal");
    assert_eq!(began(&ms, &id), (format!("{} resume {thread}", without(theirs())), String::new()));
    // The Core looks which one that is within a second of it, or at once
    // where somebody asks whether it may sleep.
    crate::asleep::Wire::new(&ms).projects(&["sleep-look", &id]).unwrap();
    to(&mut client, "chat");
    // It tells nothing of the conversation it shows, and is known by it.
    let back = client.until(|line| line.contains(r#""form":"chat""#)).join("\n");
    send(&mut client, "go on");
    let back = back + &client.until(|line| line.contains("You said: go on")).join("\n");
    assert!(!back.contains("does not say which conversation") && !back.contains("A new conversation began"), "{back}");
    // One that takes no name for that server joins the conversation alone.
    told(&ms, "codex-version", "0.163.0");
    stand_in(&ms);
    to(&mut client, "terminal");
    let deadline = patience();
    while !log(&ms).contains(&format!("argv resume {thread}")) {
        assert!(Instant::now() < deadline, "{}", log(&ms));
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Where the person begins another conversation there, the chat goes on in
/// that one as ever, though such a Codex does not tell of it.
#[test]
fn what_is_begun_in_a_chats_terminal_that_goes_without_another_projects_variables_is_the_chats() {
    let ms = agents();
    let [orbit, _] = beside_notes(&ms);
    let words: Vec<String> = program(&ms, &["--first", "first in the chat"]);
    let id = open(&ms, &orbit.0, &words.iter().map(String::as_str).collect::<Vec<_>>(), &[]);
    let (mut client, said) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":100}"#);
    client.told(&said, |line| line.contains("You said: first in the chat"));
    nth(&ms, "thread/name/set ", 1);
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    assert!(began(&ms, &id).0.starts_with("--remote unix:// -c "));
    // As a person does: not in the moment it opens.
    std::thread::sleep(Duration::from_millis(2500));
    ms.ok(&["write", &id, "/new\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("a new conversation")));
    ms.ok(&["write", &id, "typed in the new one\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("typed: typed in the new one")));
    let deadline = patience();
    while !std::fs::read_to_string(ms.dir.join("home/.codex/session_index.jsonl")).unwrap_or_default().contains("typed in the new one") {
        assert!(Instant::now() < deadline, "{}", log(&ms));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    let back = client.until(|line| line.contains("You said: typed in the new one")).join("\n");
    assert!(back.contains("A new conversation began in the Terminal."), "{back}");
}

/// Told such words, Codex says no more how it is resumed. Moonship finds that
/// out, and says them again as the Terminal comes back.
#[test]
fn a_codex_kept_from_another_projects_variables_comes_back_resumed_after_a_reboot() {
    let ms = agents();
    let [orbit, _] = beside_notes(&ms);
    ms.ok(&["projects", "share", &orbit.1, "Own", "--agent", "chat:codex", "--task", "Rename the socket"]);
    let thread = nth(&ms, "thread/name/set ", 1).split(' ').nth(1).unwrap().to_owned();
    nth(&ms, "thread/name/set ", 1);
    ms.ok(&["close", "1"]);
    let id = open(&ms, &orbit.0, &["codex", "resume", &thread], &[]);
    let words = format!("{} resume {thread}", without(theirs()));
    assert_eq!(began(&ms, &id), (words.clone(), String::new()));
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&format!("talks {id}")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    ms.reboot();
    let ran = log(&ms).matches("argv --remote").count();
    let back = ms.ok(&["restore"]).trim().to_owned();
    assert_eq!(began(&ms, &back), (words, String::new()));
    assert_eq!(log(&ms).matches("argv --remote").count(), ran + 1);
}

/// Moonship has Codex's program show a copy, and the old conversation again:
/// opened by it at the server, they are told what the program would tell.
#[test]
fn what_is_opened_in_a_terminals_codex_goes_without_what_its_server_has_of_another_project() {
    let ms = lab();
    let made = [ms.dir.join("folder"), ms.dir.join("notes")].map(|folder| {
        std::fs::create_dir_all(&folder).unwrap();
        folder.canonicalize().unwrap().display().to_string()
    });
    for root in &made {
        ms.ok(&["projects", "add", root]);
    }
    variables(&ms, &made[0], &["API_URL=of-orbit"]);
    variables(&ms, &made[1], &["STRIPE_KEY=of-notes"]);
    told(&ms, "codex-server", "API_URL=of-orbit\nSTRIPE_KEY=of-notes\n");
    let (_, mut client, first) = codex(&ms, &[], &["one", "two"]);
    let (_, answer) = back(&mut client, &message(&first, "two"));
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    // To a Mac the server is whoever answers there, not who listens: here the
    // Terminal's own program. Where it tells what that has, there is nothing
    // to go without.
    let names = if cfg!(target_os = "macos") && tells() { "" } else { r#" config={"shell_environment_policy.exclude":["STRIPE_KEY"]}"# };
    let copied = nth(&ms, "thread/fork ", 1);
    assert!(copied.ends_with(names), "{copied}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(r#""ok":true"#), "{undone}");
    let again = log(&ms).lines().rfind(|line| line.starts_with("thread/resume ")).unwrap().to_owned();
    assert!(again.ends_with(names), "{again}");
}

/// Every other agent runs its commands in its own environment: a workspace
/// that a program in Orbit's Terminal makes in Notes has nothing of Orbit's.
#[test]
fn no_other_agent_has_a_variable_of_the_project_it_was_started_from() {
    let ms = agents();
    let [orbit, notes] = two_projects(&ms);
    variables(&ms, &orbit.0, &["API_URL=of-orbit", "DATABASE_URL=of-orbit"]);
    variables(&ms, &notes.0, &["DATABASE_URL=of-notes", "STRIPE_KEY=of-notes"]);
    std::fs::write(ms.dir.join("home/.local/state/moonship/trusted"), format!("{}\n{}\n", orbit.0, notes.0)).unwrap();
    let agents = [("claude", "chat:claude"), ("pi", "chat:pi"), ("agy", "chat:antigravity"), ("opencode", "chat:opencode")];
    for (agent, _) in agents {
        let tells = format!("#!/bin/sh\necho {agent} \"${{API_URL--}}\" \"${{DATABASE_URL--}}\" \"${{STRIPE_KEY--}}\" \"${{MOONSHIP_PROJECT_VARIABLES--}}\" >> \"$HOME/{agent}.told\"\nexec /bin/cat\n");
        write_program(&ms.dir.join("bin").join(agent), tells.as_bytes());
    }
    let from = [("API_URL", "of-orbit"), ("DATABASE_URL", "of-orbit"), ("MOONSHIP_PROJECT_VARIABLES", "API_URL,DATABASE_URL")];
    for (agent, chat) in agents {
        for (n, agent_there) in [agent, chat].into_iter().enumerate() {
            let out = ms.command(&["projects", "share", &notes.1, &format!("{agent} {n}"), "--agent", agent_there]).envs(from).output().unwrap();
            assert!(out.status.success(), "{agent_there}: {}", String::from_utf8_lossy(&out.stderr));
            let deadline = patience();
            let told = loop {
                let told = std::fs::read_to_string(ms.dir.join(format!("home/{agent}.told"))).unwrap_or_default();
                if told.lines().count() > n {
                    break told;
                }
                assert!(Instant::now() < deadline, "{agent_there} did not start:\n{}", ms.ok(&["layout"]));
                std::thread::sleep(Duration::from_millis(20));
            };
            assert_eq!(told.lines().last().unwrap(), format!("{agent} - of-notes of-notes DATABASE_URL,STRIPE_KEY"), "{agent_there}: {told}");
        }
    }
}
