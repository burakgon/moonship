//! When a person last wrote to each agent, in each workspace and in each
//! project, and when they looked there: what the lists of the windows and
//! phones go by. Only what a person writes or begins counts.
use super::made_up;
use super::*;

pub(super) const WORKSPACE: u32 = 0;
const TERMINAL: u32 = 1;
const PROJECT: u32 = 2;

/// An agent that rests until a line comes. A word of its own program
/// (`/help`) changes nothing, `ask` has it ask until a key comes, and
/// anything else has it work until `rest` is in its home. One that finds
/// `works` there works by itself.
const AGENT: &str = r#"#!/bin/sh
say() { printf '\033]7501;state=%s:app=test-agent\007' "$1"; }
rests() { until [ -e "$HOME/rest" ]; do sleep 0.05; done; rm -f "$HOME/rest"; say idle; }
say idle
if [ -n "$ALONE" ]; then until [ -e "$HOME/works" ]; do sleep 0.05; done; say working; rests; fi
while read -r line; do
    case "$line" in
        /*) echo "helped" ;;
        ask) printf '\033]7501;state=blocked:kind=question:app=test-agent\007'
            stty -icanon min 1; dd bs=1 count=1 > /dev/null 2>&1; stty icanon
            say working; rests ;;
        *) say working; rests ;;
    esac
done
"#;

/// What this computer's Core tells its windows now.
fn told(host: &Host) -> Vec<(u32, String, u64, u64)> {
    sidebar_of(&Host::send(&host.0.join("r/core.sock"), &[12]).read()).wrote
}

/// When they last wrote there and looked, or nothing where none is told.
pub(super) fn at(host: &Host, kind: u32, key: &str) -> Option<(u64, u64)> {
    told(host).into_iter().find(|one| (one.0, one.1.as_str()) == (kind, key)).map(|one| (one.2, one.3))
}

fn wrote(host: &Host, kind: u32, key: &str) -> u64 {
    at(host, kind, key).unwrap_or_else(|| panic!("nothing of {kind} {key} in {:?}", told(host))).0
}

/// The clock's second, once it is another one than what was noted before.
fn later() -> u64 {
    std::thread::sleep(std::time::Duration::from_millis(1100));
    now()
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

fn is(host: &Host, terminal: u64, state: &str) {
    until(|| host.ok(&["status"]).contains(&format!("{terminal}\t{state}\t")));
}

/// A project with an agent in a workspace of its own that a person began:
/// its folder, the workspace's id and the agent's Terminal.
fn begun(host: &Host) -> (PathBuf, String, u64) {
    host.install("bin/codex", AGENT);
    let (repo, id) = host.saved_repo();
    let reply = host.ok(&["projects", "share", &id, "Review", "--agent", "codex"]);
    let terminal = integer(&reply, "terminal");
    is(host, terminal, "idle");
    (repo.canonicalize().unwrap(), row(host, "Review"), terminal)
}

/// The id of the workspace of this name.
fn row(host: &Host, name: &str) -> String {
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("no {name} in {list}"));
    row[..32].to_owned()
}

/// `moonship` as a program in a Terminal calls it, in this host's home.
fn inside(host: &Host) -> String {
    format!(
        "HOME='{home}' TMPDIR='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' '{bin}'",
        home = host.0.display(),
        bin = env!("CARGO_BIN_EXE_moonship"),
    )
}

#[test]
fn what_a_person_types_at_an_agent_counts_once_it_works_by_it_and_a_command_in_a_shell_at_once() {
    let host = Host::new();
    let began = now();
    let (repo, workspace, terminal) = begun(&host);
    let (root, agent) = (repo.to_str().unwrap(), terminal.to_string());
    let of_all = |least: u64, what: &str| {
        let all = [(TERMINAL, agent.as_str()), (WORKSPACE, workspace.as_str()), (PROJECT, root)];
        assert!(comes(|| all.iter().all(|(kind, key)| at(&host, *kind, key).is_some_and(|(wrote, looked)| wrote >= least && looked >= wrote))), "{what}: not since {least} in {:?}", told(&host));
    };
    of_all(began, "a start by a person");
    // A word for the agent's own program is none to the agent.
    let before = later();
    host.ok(&["write", &agent, "/help\r"]);
    until(|| host.ok(&["read", &agent]).contains("helped"));
    // A line it works by.
    let typed = later();
    assert!(wrote(&host, TERMINAL, &agent) < before);
    host.ok(&["write", &agent, "Fix the login\r"]);
    of_all(typed, "a line it works by");
    // One typed as it works, which it takes along.
    let typed = later();
    host.ok(&["write", &agent, "and the tests"]);
    host.ok(&["write", &agent, "\r"]);
    of_all(typed, "a line into its work");
    let came = later();
    for _ in 0..2 {
        std::fs::write(host.0.join("rest"), "").unwrap();
        until(|| !host.0.join("rest").exists());
    }
    is(&host, terminal, "idle");
    // Asked, any key answers it.
    host.ok(&["write", &agent, "ask\r"]);
    is(&host, terminal, "blocked");
    assert!(wrote(&host, TERMINAL, &agent) < came, "it ended by itself, and asked by itself");
    let typed = later();
    host.ok(&["write", &agent, "y"]);
    of_all(typed, "an answer by a key");
    // A shell of the project that they open is where they are now; and so it
    // is with a command they give it, but not with words that wait there.
    let opened = later();
    let shell = integer(&host.ok(&["projects", "open", &workspace]), "terminal").to_string();
    until(|| wrote(&host, TERMINAL, &shell) >= opened && wrote(&host, PROJECT, root) >= opened);
    let waits = later();
    host.ok(&["write", &shell, "echo so''mething"]);
    until(|| host.ok(&["read", &shell]).contains("echo so''mething"));
    assert!(wrote(&host, TERMINAL, &shell) < waits && wrote(&host, PROJECT, root) < waits, "{:?}", told(&host));
    let typed = later();
    host.ok(&["write", &shell, "\r"]);
    until(|| wrote(&host, TERMINAL, &shell) >= typed && wrote(&host, PROJECT, root) >= typed);
    // An agent begun in it by its command is one they began.
    let typed = later();
    host.ok(&["write", &shell, &format!("sh '{}'\r", host.0.join("bin/codex").display())]);
    is(&host, shell.parse().unwrap(), "idle");
    until(|| wrote(&host, TERMINAL, &shell) >= typed && wrote(&host, PROJECT, root) >= typed);
}

#[test]
fn what_an_agent_does_or_begins_is_nothing_a_person_wrote() {
    let host = Host::new();
    let (repo, workspace, terminal) = begun(&host);
    let root = repo.to_str().unwrap();
    // An agent that works by itself and rests again.
    let alone = format!("ALONE=1 sh '{}'", host.0.join("bin/codex").display());
    let by_itself = format!("printf '\\033]7501;state=idle:app=test-agent\\007'; until [ -e go ]; do sleep 0.05; done; {} open -- sh -c \"{alone}\" > opened; {} write {terminal} 'From another agent\r'; {} projects share {workspace} Second --agent codex > shared; exec cat", inside(&host), inside(&host), inside(&host));
    let opener = host.command(&["open", "--", "sh", "-c", &by_itself]).current_dir(&repo).output().unwrap();
    let opener = String::from_utf8(opener.stdout).unwrap().trim().to_owned();
    is(&host, opener.parse().unwrap(), "idle");
    // The Terminal with the first of them was opened by a person.
    until(|| wrote(&host, PROJECT, root) >= wrote(&host, TERMINAL, &opener) && wrote(&host, TERMINAL, &opener) > 0);
    let before = told(&host);
    let since = later();
    std::fs::write(repo.join("go"), "").unwrap();
    until(|| std::fs::read_to_string(repo.join("shared")).is_ok_and(|text| text.contains("terminal")));
    let read = |name: &str| std::fs::read_to_string(repo.join(name)).unwrap();
    let (opened, second) = (read("opened").trim().to_owned(), integer(&read("shared"), "terminal").to_string());
    is(&host, terminal, "working");
    is(&host, opened.parse().unwrap(), "idle");
    std::fs::write(host.0.join("works"), "").unwrap();
    is(&host, opened.parse().unwrap(), "working");
    // Each stands by when it was made; nothing else moved.
    for made in [&opened, &second] {
        until(|| at(&host, TERMINAL, made).is_some_and(|(wrote, _)| wrote >= since));
    }
    for (kind, key, wrote, _) in before {
        let now = at(&host, kind, &key).unwrap();
        assert_eq!(now.0, wrote, "{kind} {key}");
    }
    // The workspace the agent made stands by when it was made too.
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Second""#)).unwrap();
    assert!(wrote(&host, WORKSPACE, &row[..32]) >= since, "{:?}", told(&host));
    assert!(wrote(&host, PROJECT, root) < since);
    // And it may say it of its own Terminal alone.
    let says = host.ok(&["open", "--", "sh", "-c", &format!("{} list wrote {terminal} 2>&1; echo over; exec cat", inside(&host))]);
    until(|| host.ok(&["read", &says]).contains("over"));
    assert!(host.ok(&["read", &says]).contains("say that you wrote in another Terminal"), "{}", host.ok(&["read", &says]));
}

#[test]
fn a_message_and_an_answer_in_a_chat_count_and_what_a_program_sends_there_does_not() {
    let host = Host::new();
    let (repo, _) = host.saved_repo();
    let repo = repo.canonicalize().unwrap();
    let script = host.0.join("card.jsonl");
    std::fs::write(&script, "{\"after\":0,\"hold\":true,\"set\":[{\"id\":\"i1\",\"kind\":\"ask\",\"of\":\"allow\",\"title\":\"Run this command?\",\"choices\":[{\"id\":\"allow\",\"name\":\"Allow\"}],\"state\":\"open\"}]}\n").unwrap();
    let chat = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", script.to_str().unwrap()]).current_dir(&repo).output().unwrap();
    let chat = String::from_utf8(chat.stdout).unwrap().trim().to_owned();
    until(|| host.run(&["chat", "read", &chat]).status.success());
    let counts = |least: u64| {
        let all = [(TERMINAL, chat.as_str()), (PROJECT, repo.to_str().unwrap())];
        assert!(comes(|| all.iter().all(|(kind, key)| at(&host, *kind, key).is_some_and(|(wrote, _)| wrote >= least))), "not since {least} in {:?}", told(&host));
    };
    let answered = later();
    host.ok(&["chat", "answer", &chat, "i1", "allow"]);
    counts(answered);
    let sent = later();
    host.ok(&["chat", "send", &chat, "Fix the login"]);
    counts(sent);
    // A program's message goes to the agent too, and is none of theirs.
    let from = later();
    let program = host.ok(&["open", "--", "sh", "-c", &format!("{} chat send {chat} 'From a program'; echo over; exec cat", inside(&host))]);
    until(|| host.ok(&["read", &program]).contains("over"));
    assert!(host.ok(&["chat", "read", &chat]).contains("From a program"));
    assert!(wrote(&host, TERMINAL, &chat) < from && wrote(&host, PROJECT, repo.to_str().unwrap()) < from, "{:?}", told(&host));
    // Told by the chat before the next message, so that nothing of it is
    // still to come.
    let last = later();
    host.ok(&["chat", "send", &chat, "And the tests"]);
    counts(last);
}

#[test]
fn a_scheduled_run_moves_nothing_and_stands_by_when_it_was_made() {
    let host = Host::new();
    made_up::claude(&host.0);
    // The Core that this starts runs scheduled tasks.
    assert!(host.command(&["projects", "list"]).env("MOONSHIP_TASKS_CLOCK", "on").env("MOONSHIP_TASKS_SETTLE", "1").output().unwrap().status.success());
    let (repo, _) = host.saved_repo();
    let repo = repo.canonicalize().unwrap();
    let root = repo.to_str().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{root}":{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    until(|| at(&host, PROJECT, root).is_some());
    let added = wrote(&host, PROJECT, root);
    let made = host.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "wait for me", "--project", root, "--may", "edits"]);
    let since = later();
    host.ok(&["tasks", "run", field(&made, "id")]);
    // It works in a chat, whose first words are the task's.
    let log = || std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default();
    until(|| log().contains("turn wait for me"));
    let terminal = integer(&host.ok(&["tasks", "history", field(&made, "id")]), "terminal").to_string();
    let all = told(&host);
    assert!(at(&host, TERMINAL, &terminal).is_some_and(|(wrote, looked)| wrote >= since && looked == 0), "{all:?}");
    assert_eq!(wrote(&host, PROJECT, root), added, "{all:?}");
    // What a person says to it then is theirs.
    let sent = later();
    host.ok(&["chat", "send", &terminal, "now go on"]);
    until(|| wrote(&host, TERMINAL, &terminal) >= sent && wrote(&host, PROJECT, root) >= sent);
}

#[test]
fn what_was_written_when_stays_over_an_update_and_a_restart_which_gives_each_terminal_its_own() {
    let host = Host::new();
    let (repo, workspace, terminal) = begun(&host);
    let root = repo.to_str().unwrap();
    let other = host.0.join("Notes");
    std::fs::create_dir(&other).unwrap();
    host.ok(&["projects", "add", other.to_str().unwrap()]);
    let id = row(&host, "Notes");
    later();
    let shell = integer(&host.ok(&["projects", "open", &id]), "terminal").to_string();
    let typed = later();
    host.ok(&["write", &terminal.to_string(), "Fix the login\r"]);
    until(|| wrote(&host, PROJECT, root) >= typed && at(&host, TERMINAL, &shell).is_some());
    let before = told(&host);
    host.ok(&["handoff"]);
    assert_eq!(told(&host), before);
    host.ok(&["shutdown"]);
    let restored = host.ok(&["restore"]);
    let after = told(&host);
    let numbers: Vec<&str> = restored.lines().collect();
    assert_eq!(numbers.len(), 2, "{restored}");
    // The numbers are new ones; what each of them had is what it has.
    let of = |all: &[(u32, String, u64, u64)], key: &str| all.iter().find(|one| (one.0, one.1.as_str()) == (TERMINAL, key)).map(|one| (one.2, one.3));
    let times = |all: &[(u32, String, u64, u64)], keys: [&str; 2]| {
        let mut times = keys.map(|key| of(all, key).map(|(wrote, _)| wrote));
        times.sort();
        times
    };
    assert_eq!(times(&after, [numbers[0], numbers[1]]), times(&before, [&terminal.to_string(), &shell]), "{before:?} {after:?}");
    for (kind, key) in [(WORKSPACE, workspace.as_str()), (PROJECT, root), (PROJECT, other.to_str().unwrap())] {
        let wrote = |all: &[(u32, String, u64, u64)]| all.iter().find(|one| (one.0, one.1.as_str()) == (kind, key)).map(|one| one.2);
        assert_eq!(wrote(&after), wrote(&before), "{kind} {key}");
    }
    // Forgotten, a project is told no more, and neither is its workspace.
    host.ok(&["close", numbers[0]]);
    host.ok(&["close", numbers[1]]);
    host.ok(&["projects", "forget", &id]);
    assert!(comes(|| at(&host, PROJECT, other.to_str().unwrap()).is_none() && at(&host, WORKSPACE, &id).is_none()), "{:?}", told(&host));
    assert!(at(&host, PROJECT, root).is_some());
}

/// Begun by mistake and closed a moment later, with no word written in it, it
/// was nothing: its project does not stand on top for it with nothing in it.
#[test]
fn what_was_begun_and_closed_without_a_word_leaves_its_project_where_it_was() {
    let host = Host::new();
    host.install("bin/codex", AGENT);
    let (repo, id) = host.saved_repo();
    let repo = repo.canonicalize().unwrap();
    let root = repo.to_str().unwrap();
    until(|| at(&host, PROJECT, root).is_some());
    let before = (wrote(&host, WORKSPACE, &id), wrote(&host, PROJECT, root));
    let begins = |words: &[&str]| {
        let begun = later();
        let reply = host.command(&[&["open", "--"], words].concat()).current_dir(&repo).output().unwrap();
        let terminal = String::from_utf8(reply.stdout).unwrap().trim().to_owned();
        until(|| wrote(&host, TERMINAL, &terminal) >= begun && wrote(&host, PROJECT, root) >= begun);
        terminal
    };
    let closes = |terminal: &str| {
        host.ok(&["close", terminal]);
        until(|| at(&host, TERMINAL, terminal).is_none());
        (wrote(&host, WORKSPACE, &id), wrote(&host, PROJECT, root))
    };
    // An agent and a shell, and whichever of them goes first.
    let codex = host.0.join("bin/codex");
    let agent = begins(&["sh", codex.to_str().unwrap()]);
    is(&host, agent.parse().unwrap(), "idle");
    let shell = begins(&["sh", "-i"]);
    let opened = wrote(&host, TERMINAL, &shell);
    assert_eq!(closes(&agent), (opened, opened));
    assert_eq!(closes(&shell), before);
    // It is there after a restart of the computer as it was before that.
    let shell = begins(&["sh", "-i"]);
    let opened = wrote(&host, TERMINAL, &shell);
    host.ok(&["shutdown"]);
    let restored = host.ok(&["restore"]);
    assert_eq!(wrote(&host, PROJECT, root), opened);
    restored.lines().for_each(|terminal| drop(host.ok(&["close", terminal])));
    // One that was said something, by them or as it was begun, was there.
    let agent = begins(&["sh", codex.to_str().unwrap()]);
    is(&host, agent.parse().unwrap(), "idle");
    let said = later();
    host.ok(&["write", &agent, "Fix the login\r"]);
    until(|| wrote(&host, PROJECT, root) >= said);
    assert!(closes(&agent).1 >= said);
    std::fs::write(host.0.join("works"), "").unwrap();
    let words = begins(&["sh", "-c", &format!("ALONE=1 exec sh '{}'", codex.display())]);
    let begun = wrote(&host, TERMINAL, &words);
    is(&host, words.parse().unwrap(), "working");
    assert_eq!(closes(&words).1, begun);
}

/// The list `kept` as versions before 0.50 wrote it: to where it says when each
/// workspace was last touched. What came since stands behind that.
fn before_times(kept: &[u8]) -> Vec<u8> {
    let number = |at: usize| u32::from_le_bytes(kept[at..at + 4].try_into().unwrap()) as usize;
    // Behind its length, its version and its Keeper: what is put away, and what
    // is muted.
    let mut end = 4 + 1 + 12;
    assert_eq!((number(end), number(end + 4)), (0, 0), "{kept:?}");
    let touched = number(end + 8);
    end += 12;
    for _ in 0..touched {
        end += 4 + number(end) + 8;
    }
    let length = u32::try_from(end - 4).unwrap().to_le_bytes();
    [&length, &kept[4..end]].concat()
}

/// A version of before kept nothing of it: what its files say of when each
/// agent came to be as it is, and of when a workspace was looked at, stands
/// for it, so that no list begins without an order.
#[test]
fn a_computer_whose_list_was_kept_before_begins_with_what_is_known_of_then() {
    let host = Host::new();
    let (repo, workspace, terminal) = begun(&host);
    let root = repo.to_str().unwrap().to_owned();
    let agent = terminal.to_string();
    until(|| at(&host, PROJECT, &root).is_some());
    let since = sidebar_of(&Host::send(&host.0.join("r/core.sock"), &[12]).read()).since.iter().find(|(id, _)| u64::from(*id) == terminal).unwrap().1;
    let file = host.0.join("state/list");
    until(|| file.exists());
    later();
    // Neither does this Core write any more, nor the next one read before the
    // file is as that version wrote it.
    let pid = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap();
    let signal = |signal: &str| assert!(Command::new("kill").args([signal, pid.trim()]).status().unwrap().success());
    signal("-STOP");
    let kept = std::fs::read(&file).unwrap();
    std::fs::write(&file, before_times(&kept)).unwrap();
    signal("-KILL");
    until(|| at(&host, TERMINAL, &agent).is_some());
    assert_eq!(wrote(&host, TERMINAL, &agent), since);
    until(|| at(&host, WORKSPACE, &workspace).is_some() && at(&host, PROJECT, &root).is_some());
    assert_eq!((wrote(&host, WORKSPACE, &workspace), wrote(&host, PROJECT, &root)), (since, since));
}

/// The same of new work in the project's own folder, as New Work begins it.
#[test]
fn new_work_closed_before_a_word_was_written_in_it_leaves_its_project_where_it_was() {
    let host = Host::new();
    host.install("bin/codex", AGENT);
    let (repo, id) = host.saved_repo();
    let repo = repo.canonicalize().unwrap();
    let root = repo.to_str().unwrap();
    until(|| at(&host, PROJECT, root).is_some());
    let before = wrote(&host, PROJECT, root);
    let begun = later();
    let terminal = integer(&host.ok(&["projects", "share", &id, "Review", "--agent", "codex"]), "terminal").to_string();
    is(&host, terminal.parse().unwrap(), "idle");
    until(|| wrote(&host, PROJECT, root) >= begun);
    host.ok(&["close", &terminal]);
    until(|| at(&host, TERMINAL, &terminal).is_none());
    assert_eq!(wrote(&host, PROJECT, root), before);
}

/// Of two they began in one second the one that is open still holds its
/// project where it is.
#[test]
fn the_other_of_two_begun_in_one_second_holds_its_project() {
    let host = Host::new();
    host.install("bin/codex", AGENT);
    let (repo, _) = host.saved_repo();
    let repo = repo.canonicalize().unwrap();
    let root = repo.to_str().unwrap();
    until(|| at(&host, PROJECT, root).is_some());
    let begin = || String::from_utf8(host.command(&["open", "--", "sh", "-i"]).current_dir(&repo).output().unwrap().stdout).unwrap().trim().to_owned();
    for _ in 0..8 {
        later();
        let (one, two) = (begin(), begin());
        until(|| at(&host, TERMINAL, &one).is_some() && at(&host, TERMINAL, &two).is_some());
        let (first, second) = (wrote(&host, TERMINAL, &one), wrote(&host, TERMINAL, &two));
        host.ok(&["close", &one]);
        until(|| at(&host, TERMINAL, &one).is_none());
        let project = wrote(&host, PROJECT, root);
        host.ok(&["close", &two]);
        if first == second {
            return assert!(project >= second, "{project} for {second}");
        }
    }
    panic!("never in one second");
}

/// Work in the project's own folder that was closed has no row any more, and
/// its name is another's to have.
#[test]
fn the_name_of_closed_work_can_be_given_again() {
    let host = Host::new();
    let (_, id) = host.saved_repo();
    let review = |host: &Host| integer(&host.ok(&["projects", "share", &id, "Review"]), "terminal").to_string();
    let close = |host: &Host, terminal: &str| {
        host.ok(&["close", terminal]);
        until(|| at(host, TERMINAL, terminal).is_none());
    };
    let one = review(&host);
    let taken = host.command(&["projects", "share", &id, "Review"]).output().unwrap();
    assert!(!taken.status.success() && String::from_utf8_lossy(&taken.stderr).contains("already in use"), "{taken:?}");
    close(&host, &one);
    let again = review(&host);
    close(&host, &again);
    host.ok(&["projects", "share", &id, "Second"]);
    host.ok(&["projects", "rename", &row(&host, "Second"), "Review"]);
}
