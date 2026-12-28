//! A chat without a project goes on in one: in the folder its agent made, in a
//! new one, in one of the computer's projects; and comes back.
use super::claude::{STAND_IN, log, quiet, send, turn_of};
use super::*;

/// A Moonship whose home is where an agent begins without a project, as on a
/// person's computer: the chats there are at home, and say so with each
/// record.
pub(super) fn at_home() -> (Moonship, PathBuf) {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let home = ms.dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let home = home.canonicalize().unwrap();
    trust_in_records(&ms, &home);
    std::fs::write(home.join("own-folders"), "").unwrap();
    std::fs::write(home.join(".gitconfig"), "[user]\n\tname = Ada\n\temail = ada@example.com\n").unwrap();
    // A chat finds what its Moonship keeps where a person's does.
    let usual = home.join(".local/state/moonship");
    std::fs::create_dir_all(usual.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(ms.dir.join("state"), usual).unwrap();
    (ms, home)
}

/// What `program` opens in `folder` without a project: its Terminal.
pub(super) fn without(ms: &Moonship, folder: &std::path::Path, program: &str) -> String {
    let made = ms.ok(&["projects", "temp", folder.to_str().unwrap(), "--agent", program]);
    number(&made, "terminal").unwrap().to_string()
}

fn watch(ms: &Moonship, id: &str) -> (Client, String) {
    let (client, first) = Client::hello(ms, id, r#"{"hello":1,"app":"test","last":200}"#);
    (client, first.join("\n"))
}

/// Greets the chat until it says what `wanted` takes: it begins itself anew as
/// it goes, and ends every connection with that.
fn comes_to(ms: &Moonship, id: &str, wanted: impl Fn(&str) -> bool) -> (Client, String) {
    let deadline = patience();
    loop {
        let greeted = Client::greets(ms, id, r#"{"hello":1,"app":"test","last":200}"#);
        if greeted.is_some_and(|lines| wanted(&lines.join("\n"))) {
            // What it says to this client first, it says to it never again.
            let (client, first) = watch(ms, id);
            if wanted(&first) {
                return (client, first);
            }
        }
        assert!(Instant::now() < deadline, "it never came to that: {}", ms.ok(&["chat", "read", id, "--json"]));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What the command says as it is refused.
pub(super) fn refused(ms: &Moonship, args: &[&str]) -> String {
    let done = ms.command(args).output().unwrap();
    assert!(!done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stdout));
    String::from_utf8(done.stderr).unwrap()
}

pub(super) fn turn(ms: &Moonship, id: &str, key: &str, to: &str) -> String {
    ms.ok(&["projects", "turn", id, key, to]).trim().to_owned()
}

pub(super) fn look(ms: &Moonship, id: &str) -> String {
    ms.ok(&["projects", "turn-look", id]).trim().to_owned()
}

pub(super) fn own(folder: &std::path::Path) -> String {
    format!(r#"{{"to":"own","folder":"{}"}}"#, folder.display())
}

/// The list's part of projects, and that of what has none.
pub(super) fn listed(ms: &Moonship) -> (String, String) {
    let list = ms.ok(&["projects", "list"]);
    let (projects, temps) = list.split_once(r#""temps":["#).unwrap();
    (projects.to_owned(), temps.to_owned())
}

/// The lines of the agent's log that begin with `word`.
pub(super) fn logged_of(ms: &Moonship, word: &str) -> Vec<String> {
    log(ms).lines().filter(|line| line.starts_with(word)).map(str::to_owned).collect()
}

#[test]
fn a_claude_chat_goes_on_with_all_of_it_in_the_folder_it_made() {
    let (ms, home) = at_home();
    let id = without(&ms, &home, "chat:claude");
    let (mut client, _) = watch(&ms, &id);
    send(&mut client, "makes foto-adlari rename_photos.py");
    let ended = quiet(&mut client);
    let folder = home.join("foto-adlari");
    let place = folder.to_str().unwrap();
    // Its turn says what it made, once nobody works on it any more.
    if !ended.contains(r#""made":{"#) {
        let told = client.until(|l| l.contains(r#""made":{"#)).pop().unwrap();
        assert!(told.contains(&format!(r#""made":{{"folder":"{place}","name":"foto-adlari"}}"#)), "{told}");
    }
    let at = home.to_str().unwrap();
    assert_eq!(look(&ms, &id), format!(r#"{{"version":1,"can":true,"waits":"","kind":"talk","agent":"Claude Code","now":"{at}","own":[{{"folder":"{place}","how":"made","git":true,"goes":"whole"}}],"loose":["rename_photos.py"],"ends":[],"goes":"whole","prompt":""}}"#));

    // A folder the agent made is asked about, in the conversation.
    let asked = turn(&ms, &id, "press-1", &own(&folder));
    assert_eq!(asked, format!(r#"{{"version":1,"state":"trust","terminal":{id},"id":"","with":[]}}"#));
    let card = client.until(|l| l.contains(r#""trust":true"#)).join("\n");
    assert!(card.contains(&format!(r#""what":"{place}""#)) && card.contains(r#""made":true"#), "{card}");
    // Nothing is there yet, and nothing goes to the agent meanwhile.
    assert!(listed(&ms).0.contains(r#""workspaces":[]"#), "{:?}", listed(&ms));
    let ask = card_id(&card);
    assert!(client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#)).contains(r#""ok":true"#));

    let (mut client, first) = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    assert!(first.contains(&format!(r#""moved":{{"folder":"{place}","left":"rename_photos.py","from":"{at}","loose":["rename_photos.py"],"undo":true}}"#)), "{first}");
    assert!(first.contains("makes foto-adlari rename_photos.py") && first.contains("Made foto-adlari."), "{first}");
    let (projects, temps) = listed(&ms);
    assert!(projects.contains(&format!(r#""folder":"{place}""#)) && projects.contains(&format!(r#""terminals":[{id}]"#)) && !temps.contains(&format!("[{id}]")), "{projects} {temps}");
    assert!(home.join("rename_photos.py").is_file());

    // The agent begins there at once with all of the conversation, under an
    // id of its own: which model answers and what it may do is told before
    // anything is said.
    if !first.contains(r#""options":[{"#) {
        client.until(|line| line.contains(r#""options":[{"#));
    }
    send(&mut client, "and a readme");
    let told = quiet(&mut client);
    assert!(told.contains("You said: and a readme"), "{told}");
    let began = logged_of(&ms, "argv").pop().unwrap();
    let from = began.split("--resume ").nth(1).and_then(|rest| rest.split(' ').next()).unwrap().to_owned();
    let new = began.split("--session-id ").nth(1).and_then(|rest| rest.split(' ').next()).unwrap().to_owned();
    assert!(began.contains("--fork-session") && from != new, "{began}");
    assert_eq!(logged_of(&ms, "in ").pop().unwrap(), format!("in {place}"));
    let kept = in_folders(&ms, &place.replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
    assert!(kept.len() == 1 && kept[0].contains("makes foto-adlari") && kept[0].contains("and a readme"), "{kept:?}");
    // That made it final, for the chat and for the list.
    let (_, first) = watch(&ms, &id);
    assert!(!first.contains(r#""moved""#) && first.contains(&format!(r#""folder":"{place}""#)), "{first}");
    assert!(refused(&ms, &["projects", "turn-undo", &id]).contains("It has gone on there since, so it cannot be taken back."));
}

/// Waits until `is` so.
#[track_caller]
pub(super) fn becomes(ms: &Moonship, is: impl Fn() -> bool) {
    let deadline = patience();
    while !is() {
        let shown = || ["1", "2", "3"].map(|id| String::from_utf8_lossy(&ms.command(&["read", id]).output().unwrap().stdout).into_owned());
        assert!(Instant::now() < deadline, "{}\n{:?}\n{:#?}", ms.ok(&["layout"]), listed(ms), shown());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits until it can go: its agent may be starting still, or its answer be on
/// the way.
#[track_caller]
pub(super) fn can(ms: &Moonship, id: &str) {
    let deadline = patience();
    while !look(ms, id).contains(r#""can":true"#) {
        assert!(Instant::now() < deadline, "{}", look(ms, id));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The folder of the row `work` of a project.
pub(super) fn folder_of(ms: &Moonship, work: &str) -> PathBuf {
    let (projects, _) = listed(ms);
    let row = projects.split(r#"{"id":""#).find(|row| row.starts_with(work)).unwrap_or_else(|| panic!("no {work}: {projects}"));
    PathBuf::from(field(row, "folder").unwrap())
}

/// Whether the list has Terminal `id` in the project of `folder`, and nothing
/// of it without one.
pub(super) fn in_project(ms: &Moonship, id: &str, folder: &std::path::Path) -> bool {
    let (projects, temps) = listed(ms);
    projects.contains(&format!(r#""folder":"{}""#, folder.display())) && projects.contains(&format!(r#""terminals":[{id}]"#)) && !temps.contains(&format!("[{id}]"))
}

/// The row without a project that Terminal `id` is in.
pub(super) fn row_of(ms: &Moonship, id: &str) -> String {
    let (_, temps) = listed(ms);
    let row = temps.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""terminals":[{id}]"#))).unwrap_or_else(|| panic!("{temps}"));
    row.split('"').next().unwrap().to_owned()
}

pub(super) fn new(folder: &std::path::Path) -> String {
    format!(r#"{{"to":"new","folder":"{}"}}"#, folder.display())
}

/// The answer of one that is there: in the new row, which the list has.
#[track_caller]
pub(super) fn there(id: &str, answer: &str) {
    assert!(answer.starts_with(&format!(r#"{{"version":1,"state":"there","terminal":{id},"id":""#)) && answer.ends_with(r#""with":[]}"#), "{answer}");
}

/// The old conversations the computer tells of: each by its name and where it
/// goes on.
pub(super) fn told(ms: &Moonship, agent: &str) -> Vec<[String; 2]> {
    let (list, begins) = (ms.ok(&["projects", "conversations"]), format!(r#"{{"agent":"{agent}","#));
    list.split(&begins).skip(1).map(|row| [field(row, "id").unwrap(), field(row, "folder").unwrap()]).collect()
}

/// The stand-in of `agent` as a chat.
fn installs(ms: &Moonship, agent: &str) {
    let (program, stand_in) = match agent {
        "claude" => ("claude", STAND_IN),
        "codex" => ("codex", include_str!("shared.pl")),
        "pi" => ("pi", include_str!("pi.pl")),
        _ => ("agy", include_str!("acp.pl")),
    };
    write_program(&ms.dir.join("bin").join(program), stand_in.as_bytes());
}

/// A chat with `agent` without a project, at home, that was told `words`.
fn begins(ms: &Moonship, home: &std::path::Path, agent: &str, words: &[&str]) -> (String, Client) {
    installs(ms, agent);
    let id = without(ms, home, &format!("chat:{agent}"));
    let (mut client, _) = watch(ms, &id);
    for words in words {
        send(&mut client, words);
        quiet(&mut client);
    }
    (id, client)
}

/// Where the last turn of `agent` ran, as its stand-in kept it.
fn ran_in(ms: &Moonship, agent: &str) -> String {
    let kept = |name: &str| std::fs::read_to_string(ms.dir.join("home").join(name)).unwrap_or_default();
    let last = |text: String, word: &str| text.lines().rev().find_map(|line| Some(line.split_once(word)?.1.to_owned())).unwrap_or_default();
    match agent {
        "claude" => logged_of(ms, "in ").pop().unwrap()["in ".len()..].to_owned(),
        "codex" => last(kept("codex.log"), " cwd=").split(' ').next().unwrap().to_owned(),
        "pi" => {
            let told = ms.ok(&["projects", "conversations"]);
            field(told.split(r#"{"agent":"pi","#).nth(1).unwrap(), "folder").unwrap()
        }
        _ => last(kept("acp.log"), "works in "),
    }
}

/// A chat goes on in a new folder with what was said in it, is listed once from
/// that moment on, comes back as it was, and goes there again, for good once
/// something is said.
fn goes_to_a_new_folder(agent: &str, goes: &str) {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, agent, &["hello"]);
    let (at, row) = (home.to_str().unwrap(), row_of(&ms, &id));
    let was = told(&ms, agent);
    assert_eq!(was.iter().map(|[_, folder]| folder.as_str()).collect::<Vec<_>>(), [at], "{was:?}");
    let folder = home.join("hava-durumu");
    let place = folder.to_str().unwrap();
    let now = look(&ms, &id);
    assert!(now.contains(r#""can":true"#) && now.contains(r#""own":[],"loose":[],"ends":[]"#) && now.contains(&format!(r#""goes":"{goes}""#)), "{now}");
    // Nobody is asked about a folder that Moonship makes itself.
    there(&id, &turn(&ms, &id, "press-1", &format!(r#"{{"to":"new","folder":"{place}","title":"Hava Durumu"}}"#)));
    let (_, first) = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    assert!(first.contains(r#""text":"hello""#) && first.contains("You said: hello") && first.contains(&format!(r#""moved":{{"folder":"{place}","left":"","from":"{at}","loose":[],"undo":true}}"#)), "{first}");
    assert!(in_project(&ms, &id, &folder) && listed(&ms).0.contains(r#""project":"Hava Durumu""#), "{:?}", listed(&ms));
    assert_eq!(git_in(&folder, &["log", "--format=%s"]), "Begin Hava Durumu\n");
    let on = told(&ms, agent);
    assert_eq!(on.iter().map(|[_, folder]| folder.as_str()).collect::<Vec<_>>(), [place], "{on:?}");

    // Back, it is what it was, and nothing of the new one is left.
    ms.ok(&["projects", "turn-undo", &id]);
    let (mut client, first) = comes_to(&ms, &id, |first| first.contains(&format!(r#""queue":[],"folder":"{at}""#)));
    assert!(first.contains("You said: hello") && !first.contains(r#""moved""#), "{first}");
    assert_eq!((row_of(&ms, &id), told(&ms, agent)), (row, was));
    assert!(!folder.exists() && listed(&ms).0.contains(r#""workspaces":[]"#), "{:?}", listed(&ms));
    send(&mut client, "and here");
    let said = quiet(&mut client);
    assert!(said.contains("You said: and here") && !said.contains("## The person's message now"), "{said}");
    assert_eq!(ran_in(&ms, agent), at);

    // There again, and the next message is of there: it stays.
    there(&id, &turn(&ms, &id, "press-2", &new(&folder)));
    let (mut client, _) = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    send(&mut client, "and there");
    let said = quiet(&mut client);
    assert!(said.contains("You said: ") && said.contains("and there"), "{said}");
    assert_eq!(ran_in(&ms, agent), place);
    let (_, first) = watch(&ms, &id);
    assert!(first.contains(r#""text":"hello""#) && first.contains(r#""text":"and here""#) && !first.contains(r#""moved""#), "{first}");
    assert!(refused(&ms, &["projects", "turn-undo", &id]).contains("so it cannot be taken back."));
    let on = told(&ms, agent);
    assert_eq!(on.iter().map(|[_, folder]| folder.as_str()).collect::<Vec<_>>(), [place], "{on:?}");
}

/// The agent begins as the chat arrives there: Undo pressed in that moment
/// waits for it, and brings the chat back.
#[test]
fn a_chat_comes_back_also_while_its_agent_begins_there() {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, "claude", &["hello"]);
    let folder = home.join("hava-durumu");
    std::fs::write(home.join("slow-models"), "2").unwrap();
    there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
    let (_, first) = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    assert!(first.contains(r#""phase":"starting""#), "{first}");
    ms.ok(&["projects", "turn-undo", &id]);
    let (mut client, first) = comes_to(&ms, &id, |first| first.contains(&format!(r#""queue":[],"folder":"{}""#, home.display())));
    assert!(first.contains("You said: hello") && !first.contains(r#""moved""#), "{first}");
    becomes(&ms, || !folder.exists());
    send(&mut client, "and here");
    assert!(quiet(&mut client).contains("You said: and here"));
}

/// A chat that shows its agent's own program has that end as it goes, and as
/// it comes back. The stand-in draws no prompt there: where nobody can see what
/// stands at one, its person hears so first, and decides.
#[test]
fn a_chat_seen_as_a_terminal_has_its_program_end_only_after_its_person_was_told() {
    let (ms, home) = at_home();
    let (id, mut client) = begins(&ms, &home, "claude", &["hello"]);
    assert!(!look(&ms, &id).contains("unseen"));
    ms.ok(&["chat", "form", &id, "terminal"]);
    client.until(|line| line.contains(r#""form":"terminal""#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("Stand-in Claude Code in a terminal")));
    let now = look(&ms, &id);
    assert!(now.contains(r#""can":true"#) && now.contains(r#""prompt":"","unseen":true"#), "{now}");
    // In the folder it works in it stays as it is, there and back.
    let orbit = home.join("orbit");
    std::fs::create_dir(&orbit).unwrap();
    trust_in_records(&ms, &orbit);
    let stays = without(&ms, &orbit, "chat:claude");
    let (mut client, _) = watch(&ms, &stays);
    send(&mut client, "hello");
    quiet(&mut client);
    ms.ok(&["chat", "form", &stays, "terminal"]);
    client.until(|line| line.contains(r#""form":"terminal""#));
    there(&stays, &turn(&ms, &stays, "press-1", &own(&orbit)));
    ms.ok(&["projects", "turn-undo", &stays]);
    assert!(listed(&ms).1.contains(&format!("[{stays}]")), "{:?}", listed(&ms));
    let folder = home.join("hava-durumu");
    let is_told = |args: &[&str]| {
        let why = refused(&ms, args);
        assert!(why.contains("Moonship cannot see whether something is typed there and not sent."), "{why}");
    };
    is_told(&["projects", "turn", &id, "press-1", &new(&folder)]);
    assert!(!folder.exists() && listed(&ms).0.contains(r#""workspaces":[]"#), "{:?}", listed(&ms));
    there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
    comes_to(&ms, &id, |first| first.contains(r#""moved":{"#) && first.contains(r#""form":"terminal""#));
    ms.ok(&["write", &id, "and then"]);
    is_told(&["projects", "turn-undo", &id]);
    assert!(in_project(&ms, &id, &folder), "{:?}", listed(&ms));
    ms.ok(&["projects", "turn-undo", &id]);
    becomes(&ms, || listed(&ms).1.contains(&format!("[{id}]")) && !folder.exists());
}

#[test]
fn a_claude_chat_goes_on_in_a_new_folder_and_comes_back() {
    goes_to_a_new_folder("claude", "whole");
}

#[test]
fn a_codex_chat_goes_on_in_a_new_folder_and_comes_back() {
    goes_to_a_new_folder("codex", "whole");
}

#[test]
fn a_pi_chat_goes_on_in_a_new_folder_and_comes_back() {
    goes_to_a_new_folder("pi", "whole");
}

#[test]
fn an_antigravity_chat_goes_on_in_a_new_folder_with_a_summary_and_comes_back() {
    goes_to_a_new_folder("antigravity", "summary");
}

/// With a no all is as it was, and the conversation says why; asked again, it
/// asks again.
#[test]
fn a_folder_the_person_does_not_trust_changes_nothing() {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, "claude", &["makes foto-adlari"]);
    let (folder, row) = (home.join("foto-adlari"), row_of(&ms, &id));
    let starts = logged_of(&ms, "argv").len();
    let asks = format!(r#"{{"version":1,"state":"trust","terminal":{id},"id":"","with":[]}}"#);
    for key in ["press-1", "press-2"] {
        assert_eq!(turn(&ms, &id, key, &own(&folder)), asks);
        let (mut client, first) = watch(&ms, &id);
        let ask = card_id(&first);
        // What is written while it asks waits for where it will be.
        let held = client.ask(&format!(r#"{{"do":"send","text":"while {key}","when":"now","in":"{}"}}"#, home.display()));
        assert!(held.contains(r#""held":"folder""#), "{held}");
        assert!(look(&ms, &id).contains(r#""waits":"It asks you something""#), "{}", look(&ms, &id));
        let said = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"deny"}}"#)).join("\n");
        let said = if said.contains(r#""tone":"warn""#) { said } else { client.until(|l| l.contains(r#""tone":"warn""#)).join("\n") };
        assert!(said.contains("foto-adlari is not trusted. Nothing was changed."), "{said}");
        assert_eq!((row_of(&ms, &id), folder.is_dir(), listed(&ms).0.contains(r#""workspaces":[]"#)), (row.clone(), true, true));
    }
    // No agent was begun there, and what was written goes on as ever.
    let mut client = watch(&ms, &id).0;
    send(&mut client, "and more");
    quiet(&mut client);
    assert_eq!((logged_of(&ms, "in ").pop().unwrap(), logged_of(&ms, "argv").len() <= starts + 1), (format!("in {}", home.display()), true));
}

/// What waits to be sent was written for the folder before: it goes along, and
/// goes to the agent there only by its own Send.
#[test]
fn what_waits_goes_along_and_waits_there_for_its_own_send() {
    let (ms, home) = at_home();
    let (id, mut client) = begins(&ms, &home, "claude", &["hello"]);
    send(&mut client, "wait");
    client.until(|l| l.contains(r#""phase":"working""#));
    assert!(look(&ms, &id).contains(r#""can":false,"waits":"Its agent is at work""#), "{}", look(&ms, &id));
    let why = refused(&ms, &["projects", "turn", &id, "press-0", &new(&home.join("orbit"))]);
    assert!(why.contains("Its agent is at work.") && !home.join("orbit").exists(), "{why}");
    let waits = field(&client.ask(r#"{"do":"send","text":"sort them by day","when":"after"}"#), "id").unwrap();
    client.ask(r#"{"do":"stop"}"#);
    client.until(|l| l.contains(r#""held":"Paused since you stopped it.""#));
    let folder = home.join("hava-durumu");
    there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
    let (mut client, first) = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    let item = item(&first, &waits).unwrap();
    assert!(item.contains(&format!(r#""for":"{}""#, home.display())) && item.contains(r#""state":"waiting""#), "{first}");
    // Nothing went, so it can be undone still; and a client of before, which
    // says no folder, has its words go where the conversation works.
    client.ask(r#"{"do":"go"}"#);
    let (mut client, first) = watch(&ms, &id);
    assert!(first.contains(r#""moved":{"#) && !log(&ms).contains("sort them by day"), "{first}");
    send(&mut client, "and a readme");
    assert!(quiet(&mut client).contains("You said: and a readme"));
    assert!(client.ask(&format!(r#"{{"do":"now","id":"{waits}","in":"{}"}}"#, folder.display())).contains(r#""ok":true"#));
    client.until(|l| l.contains("You said: sort them by day"));
}

/// One whose agent does not take it up there is where it was, and says why.
#[test]
fn a_chat_whose_agent_does_not_begin_there_is_where_it_was() {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, "claude", &["hello"]);
    let (folder, row) = (home.join("hava-durumu"), row_of(&ms, &id));
    write_program(&ms.dir.join("bin/claude"), b"#!/bin/sh\necho 'Your login is over.' >&2\nexit 1\n");
    let why = refused(&ms, &["projects", "turn", &id, "press-1", &new(&folder)]);
    assert!(why.contains("Nothing was changed."), "{why}");
    assert_eq!((row_of(&ms, &id), listed(&ms).0.contains(r#""workspaces":[]"#)), (row, true));
    becomes(&ms, || !folder.exists());
    installs(&ms, "claude");
    let (mut client, first) = watch(&ms, &id);
    assert!(!first.contains(r#""moved""#), "{first}");
    send(&mut client, "and more");
    assert!(quiet(&mut client).contains("You said: and more"));
    assert_eq!(ran_in(&ms, "claude"), home.to_str().unwrap());
}

/// Pressed in two windows at once it goes to one place, once; the same press
/// again hears the same.
#[test]
fn two_windows_that_turn_it_at_once_make_one_project() {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, "claude", &["hello"]);
    let presses: Vec<_> = ["orbit", "notes"].into_iter().map(|name| ms.command(&["projects", "turn", &id, name, &new(&home.join(name))]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap()).collect();
    let came: Vec<_> = presses.into_iter().map(|press| press.wait_with_output().unwrap()).collect();
    let went: Vec<bool> = came.iter().map(|came| came.status.success()).collect();
    assert!(went == [true, false] || went == [false, true], "{came:?}");
    let (first, second) = if went[0] { ("orbit", 1) } else { ("notes", 0) };
    let why = String::from_utf8_lossy(&came[second].stderr);
    assert!(why.contains("It is on its way to a project already.") || why.contains("It is in a project already.") || why.contains("It goes to another folder now: a moment."), "{why}");
    assert!(in_project(&ms, &id, &home.join(first)), "{:?}", listed(&ms));
    assert_eq!(turn(&ms, &id, first, &new(&home.join(first))), String::from_utf8_lossy(&came[1 - second].stdout).trim());
    becomes(&ms, || !home.join(if went[0] { "notes" } else { "orbit" }).exists());
}

/// A chat in which nothing was said begins in its project with the first words.
#[test]
fn a_chat_in_which_nothing_was_said_begins_there() {
    for agent in ["claude", "codex", "pi", "antigravity"] {
        let (ms, home) = at_home();
        let (id, _client) = begins(&ms, &home, agent, &[]);
        can(&ms, &id);
        let folder = home.join("hava-durumu");
        there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
        let (mut client, _) = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
        send(&mut client, "hello");
        let said = quiet(&mut client);
        assert!(said.contains("You said: hello"), "{agent}: {said}");
        assert_eq!(ran_in(&ms, agent), folder.to_str().unwrap(), "{agent}");
    }
}

/// To a project of the computer, and to a new branch of it, which goes again
/// where it is taken back.
#[test]
fn a_chat_goes_to_a_project_of_the_computer_or_a_new_branch_of_it() {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, "claude", &["hello"]);
    let (orbit, project) = project(&ms, &home, "orbit", "");
    // The project itself: its row has it, and back it has none.
    let answer = turn(&ms, &id, "press-1", &format!(r#"{{"to":"project","id":"{project}"}}"#));
    assert_eq!(answer, format!(r#"{{"version":1,"state":"there","terminal":{id},"id":"{project}","with":[]}}"#));
    comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    assert!(in_project(&ms, &id, &orbit), "{:?}", listed(&ms));
    ms.ok(&["projects", "turn-undo", &id]);
    comes_to(&ms, &id, |first| first.contains(&format!(r#""queue":[],"folder":"{}""#, home.display())));
    row_of(&ms, &id);
    // A new branch: in a folder of its own beside the others of the project.
    let branches = git_in(&orbit, &["branch", "--format=%(refname:short)"]);
    let answer = turn(&ms, &id, "press-2", &format!(r#"{{"to":"branch","id":"{project}"}}"#));
    there(&id, &answer);
    let work = field(&answer, "id").unwrap();
    assert_ne!(work, project);
    let tree = folder_of(&ms, &work);
    assert!(tree.join(".git").is_file() && tree != orbit, "{}", tree.display());
    comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    ms.ok(&["projects", "turn-undo", &id]);
    comes_to(&ms, &id, |first| first.contains(&format!(r#""queue":[],"folder":"{}""#, home.display())));
    becomes(&ms, || !tree.exists());
    assert_eq!(git_in(&orbit, &["branch", "--format=%(refname:short)"]), branches);
    // One that has something in it stays, though its conversation goes back.
    let answer = turn(&ms, &id, "press-3", &format!(r#"{{"to":"branch","id":"{project}"}}"#));
    let tree = folder_of(&ms, &field(&answer, "id").unwrap());
    comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    std::fs::write(tree.join("notes.md"), "mine\n").unwrap();
    ms.ok(&["projects", "turn-undo", &id]);
    comes_to(&ms, &id, |first| first.contains(&format!(r#""queue":[],"folder":"{}""#, home.display())));
    std::thread::sleep(Duration::from_millis(500));
    assert!(tree.join("notes.md").is_file());
}

/// A repository `name` at home that is a project, trusted by Claude Code, with
/// `setup` for each new branch; and the id of its own row.
pub(super) fn project(ms: &Moonship, home: &std::path::Path, name: &str, setup: &str) -> (PathBuf, String) {
    let root = repository(&home.join(name));
    let place = root.to_str().unwrap();
    let row = field(ms.ok(&["projects", "add", place]).split(r#""workspaces":["#).nth(1).unwrap(), "id").unwrap();
    if !setup.is_empty() {
        ms.ok(&["projects", "setup", place, "--set", setup]);
    }
    let trusted = |folder: &str| format!(r#""{folder}":{{"hasTrustDialogAccepted":true}}"#);
    std::fs::write(home.join(".claude.json"), format!(r#"{{"projects":{{{},{}}}}}"#, trusted(home.to_str().unwrap()), trusted(place))).unwrap();
    (root, row)
}

/// What sets a new branch up waits for the first message there, as the branch
/// may go again until then; and the message waits for that.
#[test]
fn a_new_branch_is_set_up_before_the_first_message_goes() {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, "claude", &["hello"]);
    let (_, row) = project(&ms, &home, "orbit", "sleep 0.3; echo ready > set-up");
    let goes = |key: &str| {
        let answer = turn(&ms, &id, key, &format!(r#"{{"to":"branch","id":"{row}"}}"#));
        there(&id, &answer);
        let tree = folder_of(&ms, &field(&answer, "id").unwrap());
        (comes_to(&ms, &id, |first| first.contains(r#""moved":{"#)).0, tree)
    };
    let (client, tree) = goes("press-1");
    std::thread::sleep(Duration::from_millis(700));
    assert!(tree.is_dir() && !tree.join("set-up").exists());
    drop(client);
    ms.ok(&["projects", "turn-undo", &id]);
    let (mut client, first) = comes_to(&ms, &id, |first| first.contains(&format!(r#""queue":[],"folder":"{}""#, home.display())));
    assert!(!first.contains(r#""kind":"step","turn":null"#), "{first}");
    becomes(&ms, || !tree.exists());
    // Back at home nothing is set up with what is said.
    send(&mut client, "and here");
    assert!(quiet(&mut client).contains("You said: and here"));
    let (mut client, tree) = goes("press-2");
    send(&mut client, "and there");
    assert!(quiet(&mut client).contains("You said: and there"));
    assert_eq!(std::fs::read_to_string(tree.join("set-up")).unwrap(), "ready\n");
    let (_, first) = watch(&ms, &id);
    let at = |word: &str| first.find(word).unwrap_or_else(|| panic!("no {word}: {first}"));
    assert!(at(r#""text":"and here""#) < at(r#""id":"setup""#) && at(r#""id":"setup""#) < at(r#""text":"and there""#), "{first}");
    assert_eq!(ran_in(&ms, "claude"), tree.to_str().unwrap());
    assert!(refused(&ms, &["projects", "turn-undo", &id]).contains("so it cannot be taken back."));
}

/// It goes on in the very work tree of a project that was chosen.
#[test]
fn a_chat_goes_to_a_work_tree_of_a_project() {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, "claude", &["hello"]);
    let (root, row) = project(&ms, &home, "orbit", "");
    let tree = home.join("rain");
    git_in(&root, &["worktree", "add", "-q", "-b", "rain", tree.to_str().unwrap()]);
    let place = format!(r#""folder":"{}""#, tree.display());
    let projects = ms.ok(&["projects", "add", tree.to_str().unwrap()]);
    let work = projects.split(r#"{"id":""#).find(|one| one.contains(&place)).and_then(|one| one.split('"').next()).unwrap().to_owned();
    // A work tree of a repository that is trusted is too.
    let answer = turn(&ms, &id, "press-1", &format!(r#"{{"to":"project","id":"{row}","work":"{work}"}}"#));
    assert_eq!(answer, format!(r#"{{"version":1,"state":"there","terminal":{id},"id":"{work}","with":[]}}"#));
    let (mut client, _) = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    // Undo leaves it: it was there.
    ms.ok(&["projects", "turn-undo", &id]);
    drop(client);
    comes_to(&ms, &id, |first| first.contains(&format!(r#""queue":[],"folder":"{}""#, home.display())));
    std::thread::sleep(Duration::from_millis(300));
    assert!(tree.join(".git").is_file());
    there(&id, &turn(&ms, &id, "press-2", &format!(r#"{{"to":"project","id":"{row}","work":"{work}"}}"#)));
    client = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#)).0;
    send(&mut client, "and there");
    assert!(quiet(&mut client).contains("You said: and there"));
    assert_eq!(ran_in(&ms, "claude"), tree.to_str().unwrap());
}

/// It goes on in its project after the computer started anew, and once its tab
/// is gone from the list of old conversations, by the name it had before too.
#[test]
fn a_chat_that_went_goes_on_there_after_a_restart_and_from_the_list() {
    for agent in ["claude", "codex", "pi", "antigravity"] {
        let (ms, home) = at_home();
        let (id, _client) = begins(&ms, &home, agent, &["hello"]);
        let [before, _] = told(&ms, agent).pop().unwrap();
        let folder = home.join("hava-durumu");
        let place = folder.to_str().unwrap();
        there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
        comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
        ms.reboot();
        let id = ms.ok(&["restore"]).trim().to_owned();
        let (mut client, first) = comes_to(&ms, &id, |first| first.contains(r#""text":"hello""#));
        assert!(in_project(&ms, &id, &folder) && first.contains(&format!(r#""folder":"{place}""#)), "{agent}: {first} {:?}", listed(&ms));
        let one = |why: &str| {
            let on = told(&ms, agent);
            assert_eq!(on.iter().map(|[_, folder]| folder.as_str()).collect::<Vec<_>>(), [place], "{agent}, {why}: {on:?}");
        };
        one("after a restart");
        send(&mut client, "and there");
        let said = quiet(&mut client);
        assert!(said.contains("and there"), "{agent}: {said}");
        assert_eq!(ran_in(&ms, agent), place, "{agent}");
        one("after a message");
        // Its tab closed, it is opened again where it went.
        drop(client);
        ms.ok(&["close", &id]);
        let [now, _] = told(&ms, agent).pop().unwrap();
        for of in [&before, &now] {
            // Its program ends in a moment, and runs on elsewhere until then.
            let resume = ["projects", "resume", agent, of, "chat"];
            let ends = Instant::now() + Duration::from_secs(10);
            let opened = loop {
                let out = ms.run(&resume);
                if out.status.success() {
                    break String::from_utf8(out.stdout).unwrap();
                }
                let said = String::from_utf8_lossy(&out.stderr).into_owned();
                assert!(said.contains("running outside Moonship") && Instant::now() < ends, "{agent}: {said}");
                std::thread::sleep(Duration::from_millis(50));
            };
            let id = number(&opened, "terminal").unwrap().to_string();
            let (_, first) = comes_to(&ms, &id, |first| first.contains(r#""text":"hello""#));
            assert!(in_project(&ms, &id, &folder) && first.contains(&format!(r#""folder":"{place}""#)), "{agent}: {first} {:?}", listed(&ms));
            one("opened again");
            ms.ok(&["close", &id]);
        }
    }
}

/// One without a project comes back after a restart with what it made, and goes
/// on there then.
#[test]
fn a_chat_goes_on_in_what_it_made_before_a_restart() {
    let (ms, home) = at_home();
    let (id, mut client) = begins(&ms, &home, "claude", &["makes foto-adlari"]);
    let folder = home.join("foto-adlari");
    if !ms.ok(&["chat", "read", &id, "--json"]).contains(r#""made":{"#) {
        client.until(|l| l.contains(r#""made":{"#));
    }
    becomes(&ms, || listed(&ms).1.contains(r#""saved":true"#));
    drop(client);
    ms.reboot();
    let id = ms.ok(&["restore"]).trim().to_owned();
    let (mut client, first) = comes_to(&ms, &id, |first| first.contains(r#""made":{"#));
    assert!(!in_project(&ms, &id, &folder) && first.contains("Made foto-adlari."), "{first}");
    assert!(turn(&ms, &id, "press-1", &own(&folder)).contains(r#""state":"trust""#));
    let ask = card_id(&client.until(|l| l.contains(r#""trust":true"#)).join("\n"));
    assert!(client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#)).contains(r#""ok":true"#));
    comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    assert!(in_project(&ms, &id, &folder), "{:?}", listed(&ms));
}

/// To go back to a message from before it went takes back the words, and says
/// why no files go with them.
#[test]
fn a_turn_from_before_goes_back_in_words_alone() {
    let (ms, home) = at_home();
    let (id, _client) = begins(&ms, &home, "claude", &["makes foto-adlari", "hello"]);
    let folder = home.join("hava-durumu");
    there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
    let (mut client, first) = comes_to(&ms, &id, |first| first.contains(r#""moved":{"#));
    // Neither does it ask any more to make a project of what it made.
    let before = turn_of(&first);
    let old = item(&first, &before).unwrap();
    assert!(old.contains(r#""checkpoint":{"why":"its files were in ~ then."}"#) && !old.contains(r#""made":{"#), "{old}");
    send(&mut client, "and more");
    let said = quiet(&mut client);
    let now = item(&said, &turn_of(&said)).unwrap_or_default().to_owned();
    assert!(!now.contains("then."), "{said}");
    let asked = first.split(r#"{"id":""#).find(|item| item.contains(r#""text":"hello""#)).and_then(|item| item.split('"').next()).unwrap().to_owned();
    let why = client.ask(&format!(r#"{{"do":"rewind","id":"{asked}","files":true}}"#));
    assert!(why.contains(r#""error":"This turn has no checkpoint of its files.""#), "{why}");
    let back = client.ask(&format!(r#"{{"do":"rewind","id":"{asked}"}}"#));
    assert!(back.contains(r#""ok":true"#) && back.contains(r#""text":"hello""#), "{back}");
    send(&mut client, "hello again");
    assert!(quiet(&mut client).contains("You said: hello again"));
    assert_eq!(ran_in(&ms, "claude"), folder.to_str().unwrap());
}
