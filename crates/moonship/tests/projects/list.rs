//! The list a person keeps tidy and the bell's notifications, as the Core
//! keeps them: a question that is open is never put out of sight, a
//! program in a Terminal acts on its own row alone and speaks in its own
//! name, and no request makes the Core carry what it should not.
use super::*;
use std::io::{BufRead, BufReader};

/// A workspace made for a task in `project`: its id and its folder.
fn workspace(host: &Host, project: &str, name: &str) -> (String, String) {
    host.ok(&["projects", "create", project, name]);
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("{list}"));
    (row[..32].to_owned(), field(row, "folder").to_owned())
}

/// An agent that asks, in a Terminal opened in `folder`: its number, once
/// the Core knows it asks.
fn asking(host: &Host, folder: &std::path::Path) -> String {
    let asks = r"printf '\033]7501;state=blocked:kind=question:app=test-agent\033\\'; exec cat";
    let out = host.command(&["open", "--", "sh", "-c", asks]).current_dir(folder).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    until(|| host.ok(&["status"]).contains(&format!("{id}\tblocked\t")));
    id
}

#[test]
fn a_question_open_now_is_never_put_out_of_sight_but_may_be_snoozed() {
    let host = Host::new();
    let (_, project) = host.saved_repo();
    let (workspace, folder) = workspace(&host, &project, "Fix login");
    // An agent of the workspace asks: the workspace is not archived.
    asking(&host, std::path::Path::new(&folder));
    assert!(host.fails(&["list", "archive", &workspace]).contains("It asks you. Answer it, or snooze it."));
    // An agent of its own asks: it is not Done, by the person or by a rule.
    let agent = asking(&host, &host.0);
    assert!(host.fails(&["list", "done", &agent]).contains("It asks you. Answer it, or snooze it."));
    assert_eq!(host.ok(&["list", "done", &agent, "merged"]), r#"{"done":false}"#);
    assert!(!host.ok(&["list", "rows"]).contains(r#""put":"done""#));
    assert!(!host.ok(&["list", "rows"]).contains(r#""put":"archived""#));
    // Later, the person said: it waits for its time, still unread.
    assert_eq!(host.ok(&["list", "snooze", &agent, "+3600"]), r#"{"done":true}"#);
    assert!(host.ok(&["list", "rows"]).contains(&format!(r#"{{"terminal":{agent},"put":"snoozed""#)));
}

#[test]
fn a_program_in_a_terminal_puts_away_its_own_row_alone_and_posts_in_its_own_name() {
    let host = Host::new();
    let (_, project) = host.saved_repo();
    let (workspace, _) = workspace(&host, &project, "Fix login");
    let other = host.ok(&["open", "--", "cat"]);
    // What a program in a Terminal asks of the list, each answer told.
    let out = host.0.join("inside");
    let script = format!(
        r#"run() {{ echo "== $*"; HOME='{home}' TMPDIR='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' '{bin}' list "$@" 2>&1; echo "exit $?"; }}
run done {other}; run snooze {other} +3600; run restore {other}; run archive {workspace}; run mute {workspace} on; run mute {other} on; run read all
run notify asks 'Claude asks you'
run notify checks 'Checks failed' 'Two of five' '' 0 https://example.com/pull/7 pr-7
run done "$MOONSHIP_TERMINAL"; run restore "$MOONSHIP_TERMINAL"; echo end"#,
        home = host.0.display(),
        bin = env!("CARGO_BIN_EXE_moonship"),
    );
    std::fs::write(host.0.join("asks.sh"), script).unwrap();
    let line = format!("sh '{}' > '{}' 2>&1", host.0.join("asks.sh").display(), out.display());
    let program = host.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|text| text.ends_with("end\n")));
    let said = std::fs::read_to_string(&out).unwrap();
    let answer = |asked: &str| {
        let rest = said.split(&format!("== {asked}\n")).nth(1).and_then(|rest| rest.split("\n== ").next()).unwrap_or_else(|| panic!("{asked}: {said}"));
        rest.trim_end().trim_end_matches("end").trim_end().to_owned()
    };
    for asked in [format!("done {other}"), format!("snooze {other} +3600"), format!("restore {other}")] {
        assert!(answer(&asked).contains("Moonship cannot tell a person from a program inside a Terminal, so nothing there can") && answer(&asked).contains("another Terminal's row. Use the App, or a shell outside Moonship.") && answer(&asked).ends_with("exit 1"), "{said}");
    }
    for asked in [format!("archive {workspace}"), format!("mute {workspace} on"), format!("mute {other} on"), "read all".to_owned()] {
        assert!(answer(&asked).contains("Moonship cannot tell a person from a program inside a Terminal, so nothing there can") && answer(&asked).contains("Use the App, or a shell outside Moonship.") && answer(&asked).ends_with("exit 1"), "{said}");
    }
    assert!(answer("notify asks Claude asks you").contains("posts only checks and tasks"), "{said}");
    assert_eq!(answer("notify checks Checks failed Two of five  0 https://example.com/pull/7 pr-7"), "{\"done\":true}\nexit 0", "{said}");
    assert_eq!(answer(&format!("done {program}")), "{\"done\":true}\nexit 0", "{said}");
    assert_eq!(answer(&format!("restore {program}")), "{\"done\":true}\nexit 0", "{said}");
    // Nothing of another row changed; the post is in its own name.
    assert_eq!(host.ok(&["list", "rows"]), r#"{"version":1,"rows":[],"muted":[]}"#);
    let bell = host.ok(&["list", "notifications", "--json"]);
    // Its Terminal is its own, whatever it named.
    assert!(bell.contains(&format!(r#""terminal":{program},"link":"https://example.com/pull/7","about":"From Terminal {program}""#)), "{bell}");
    assert!(!bell.contains("Claude asks you"), "{bell}");
    // One with the same key from the person's side is another entry: a
    // program never takes a place it did not post.
    host.ok(&["list", "notify", "checks", "Checks passed", "", "", "0", "", "pr-7"]);
    let bell = host.ok(&["list", "notifications", "--json"]);
    assert!(bell.contains("Checks failed") && bell.contains("Checks passed"), "{bell}");
}

#[test]
fn a_request_of_the_list_larger_than_a_few_kib_is_refused_before_anything_is_kept() {
    let host = Host::new();
    let large = "a".repeat(20_000);
    assert!(host.fails(&["list", "notify", "tasks", "hi", "", &large]).contains("KiB at most"));
    assert!(host.fails(&["list", "notify", "tasks", &large]).contains("KiB at most"));
    assert_eq!(host.ok(&["list", "notifications", "--json"]), r#"{"version":1,"unread":0,"revision":0,"notifications":[]}"#);
    // Under it, a word where the workspace stands that is no workspace's id
    // is not kept.
    host.ok(&["list", "notify", "tasks", "hi", "", &"a".repeat(5000)]);
    let bell = host.ok(&["list", "notifications", "--json"]);
    assert!(bell.contains(r#""title":"hi","body":"","workspace":"","#) && bell.len() < 1000, "{bell}");
}

/// An agent that works until a line comes, then asks: a script in `home`.
fn works_then_asks(host: &Host) -> std::path::PathBuf {
    let path = host.0.join("works.sh");
    std::fs::write(&path, r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=blocked:kind=question\033\\'; exec cat").unwrap();
    path
}

/// An agent that works until a line comes, then is at rest; each line more
/// and it works and rests again.
fn works_then_rests(host: &Host) -> String {
    let script = r"while :; do printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=idle:app=test-agent\033\\'; read x; done";
    host.ok(&["open", "--", "sh", "-c", script])
}

#[test]
fn one_at_rest_is_marked_as_unread_until_it_is_looked_at_and_no_other_is() {
    let host = Host::new();
    let agent = works_then_rests(&host);
    let status = |state: &str| until(|| host.ok(&["status"]).contains(&format!("{agent}\t{state}\t")));
    status("working");
    let unread = |unread: bool| until(|| host.ok(&["layout"]).lines().any(|line| line == format!("unseen {agent}")) == unread);
    let refused = "Only a conversation at rest can be marked as unread.";
    assert!(host.fails(&["list", "unseen", &agent]).contains(refused));
    assert!(host.fails(&["list", "unseen", "99"]).contains("no terminal 99"));
    // No agent runs there: it is no conversation.
    let shell = host.ok(&["open", "--", "cat"]);
    assert!(host.fails(&["list", "unseen", &shell]).contains(refused));
    host.ok(&["write", &agent, "\r"]);
    status("idle");
    unread(false);
    // Every window and phone is told it as an answer nobody read, once.
    assert_eq!(told(&host, &agent), "idle");
    assert_eq!(host.ok(&["list", "unseen", &agent]), r#"{"done":true}"#);
    unread(true);
    assert_eq!(told(&host, &agent), "done");
    assert_eq!(host.ok(&["list", "unseen", &agent]), r#"{"done":false}"#);
    assert_eq!(host.ok(&["list", "notifications", "--json"]), r#"{"version":1,"unread":0,"revision":0,"notifications":[]}"#);
    assert_eq!(host.ok(&["list", "seen", &agent]), r#"{"done":true}"#);
    unread(false);
    assert_eq!(told(&host, &agent), "idle");
}

#[test]
fn a_chat_says_how_it_stands_and_a_program_speaks_for_no_other() {
    let host = Host::new();
    let chat = host.ok(&["open", "--", "cat"]);
    let row = |id: &str, draft: bool, agents: u32| format!(r#"{{"terminal":{id},"draft":{draft},"agents":{agents}}}"#);
    let told = |rows: &[String]| {
        let chats = if rows.is_empty() { String::new() } else { format!(r#","chats":[{}]"#, rows.join(",")) };
        host.ok(&["list", "rows"]) == format!(r#"{{"version":1,"rows":[],"muted":[]{chats}}}"#)
    };
    assert!(told(&[]));
    // A word of a later version is passed over.
    assert_eq!(host.ok(&["list", "chat", &chat, "draft", "agents=2", "later=1"]), r#"{"done":true}"#);
    assert!(told(&[row(&chat, true, 2)]));
    assert_eq!(host.ok(&["list", "chat", &chat, "draft", "agents=2"]), r#"{"done":false}"#);
    assert_eq!(host.ok(&["list", "chat", &chat, "agents=1"]), r#"{"done":true}"#);
    assert!(told(&[row(&chat, false, 1)]));
    assert!(host.fails(&["list", "chat", "99", "draft"]).contains("no terminal 99"));
    // The chat of a Terminal says it of that alone. And whether a row is
    // unread, or marked as Done by a rule, is its person's to say.
    let answered = host.0.join("answered");
    let asks = [format!("chat {chat} draft"), "unseen $MOONSHIP_TERMINAL".into(), "keep $MOONSHIP_TERMINAL on".into(), "chat $MOONSHIP_TERMINAL draft".into()];
    let asks = asks.map(|words| format!("{} list {words} >> '{}' 2>&1; ", inside(&host), answered.display())).concat();
    let line = format!("{asks}exec cat");
    let own = host.ok(&["open", "--", "sh", "-c", &line]);
    until(|| told(&[row(&chat, false, 1), row(&own, true, 0)]));
    let answered = std::fs::read_to_string(&answered).unwrap();
    for refused in ["speak for the chat of another Terminal", "nothing there can mark an answer unread", "nothing there can keep a row from being marked as Done"] {
        assert!(answered.contains(refused), "{answered}");
    }
    // With its Terminal it is gone.
    host.ok(&["close", &chat]);
    until(|| told(&[row(&own, true, 0)]));
    assert_eq!(host.ok(&["list", "chat", &own]), r#"{"done":true}"#);
    assert!(told(&[]));
}

/// How the lists of windows and phones are told Terminal `id` is.
fn told(host: &Host, id: &str) -> String {
    let mut child = host.command(&["sidebar"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok);
    let line = lines.find(|line| line.starts_with(&format!("terminal {id}\t"))).unwrap();
    let _ = child.kill();
    let _ = child.wait();
    line.split('\t').nth(4).unwrap().to_owned()
}

#[test]
fn a_row_its_person_keeps_or_pinned_is_marked_by_no_rule_and_by_them() {
    let host = Host::new();
    let (_, project) = host.saved_repo();
    let (workspace, folder) = workspace(&host, &project, "Fix login");
    assert!(host.fails(&["list", "keep", "99", "on"]).contains("no row 99 on this computer"));
    assert_eq!(host.ok(&["list", "keep", &workspace, "on"]), r#"{"done":true}"#);
    assert!(host.ok(&["list", "rows"]).ends_with(&format!(r#""muted":[],"kept":["{workspace}"]}}"#)));
    assert_eq!(host.ok(&["list", "done", &workspace, "merged"]), r#"{"done":false}"#);
    assert!(host.ok(&["list", "rows"]).contains(r#""rows":[]"#));
    // The person marks it all the same.
    assert_eq!(host.ok(&["list", "done", &workspace]), r#"{"done":true}"#);
    host.ok(&["list", "restore", &workspace]);
    assert_eq!(host.ok(&["list", "keep", &workspace, "off"]), r#"{"done":true}"#);
    // A tab of it that is pinned is there to stay as well.
    let out = host.command(&["open", "--", "cat"]).current_dir(&folder).output().unwrap();
    let tab = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    host.ok(&["pin", &tab]);
    assert_eq!(host.ok(&["list", "done", &workspace, "merged"]), r#"{"done":false}"#);
    assert_eq!(host.ok(&["list", "done", &tab, "merged"]), r#"{"done":false}"#);
    host.ok(&["unpin", &tab]);
    assert_eq!(host.ok(&["list", "done", &workspace, "merged"]), r#"{"done":true}"#);
}

/// `moonship` as a program in a Terminal calls it, in this host's home.
pub(super) fn inside(host: &Host) -> String {
    format!(
        "HOME='{home}' TMPDIR='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' '{bin}'",
        home = host.0.display(),
        bin = env!("CARGO_BIN_EXE_moonship"),
    )
}

#[test]
fn a_row_put_away_comes_back_once_an_agent_of_it_asks_and_a_helpers_number_names_its_tab() {
    let host = Host::new();
    let (_, project) = host.saved_repo();
    let (workspace, folder) = workspace(&host, &project, "Fix login");
    let works = works_then_asks(&host);
    let status = |id: &str, state: &str| until(|| host.ok(&["status"]).contains(&format!("{id}\t{state}\t")));
    // A workspace archived while its agent works comes back once it asks:
    // its Terminal changed, and the Core names the workspace.
    let out = host.command(&["open", "--", "sh", works.to_str().unwrap()]).current_dir(&folder).output().unwrap();
    let agent = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    status(&agent, "working");
    assert_eq!(host.ok(&["list", "archive", &workspace]), r#"{"done":true}"#);
    host.ok(&["write", &agent, "\r"]);
    until(|| !host.ok(&["list", "rows"]).contains("archived"));
    // An agent that opened a Helper: Done by the Helper's number is its
    // tab's, and the Helper's question brings the tab back.
    let told = host.0.join("helper");
    let line = format!("{} open -- sh '{}' > '{}'; exec cat", inside(&host), works.display(), told.display());
    let opener = host.ok(&["open", "--", "sh", "-c", &line]);
    until(|| std::fs::read_to_string(&told).is_ok_and(|id| !id.trim().is_empty()));
    let helper = std::fs::read_to_string(&told).unwrap().trim().to_owned();
    status(&helper, "working");
    assert_eq!(host.ok(&["list", "done", &helper]), r#"{"done":true}"#);
    let rows = host.ok(&["list", "rows"]);
    assert!(rows.contains(&format!(r#"{{"terminal":{opener},"put":"done""#)), "{rows}");
    host.ok(&["write", &helper, "\r"]);
    until(|| host.ok(&["list", "rows"]) == r#"{"version":1,"rows":[],"muted":[]}"#);
}

#[test]
fn a_programs_post_goes_to_its_own_terminal_and_comes_a_few_times_a_minute() {
    let host = Host::new();
    let (_, project) = host.saved_repo();
    let (workspace, _) = workspace(&host, &project, "Fix login");
    let other = host.ok(&["open", "--", "cat"]);
    let out = host.0.join("posted");
    let script = format!(
        r#"m="{inside}"
eval "$m list notify checks 'Sign in to GitHub again' 'Your token expired' {workspace} {other} https://example.com/a" > /dev/null 2>&1
i=0; while [ $i -lt 29 ]; do eval "$m list notify tasks 'Ran $i'" > /dev/null 2>&1; i=$((i+1)); done
eval "$m list notify tasks 'One too many'"; echo "exit $?"; echo end"#,
        inside = inside(&host).replace('"', "\\\""),
    );
    std::fs::write(host.0.join("posts.sh"), script).unwrap();
    let line = format!("sh '{}' > '{}' 2>&1; exec cat", host.0.join("posts.sh").display(), out.display());
    let program = host.ok(&["open", "--", "sh", "-c", &line]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|text| text.ends_with("end\n")));
    let said = std::fs::read_to_string(&out).unwrap();
    assert!(said.contains(&format!("Too many notifications from Terminal {program} in a minute.")) && said.ends_with("exit 1\nend\n"), "{said}");
    // The press goes to the poster, whatever Terminal or workspace it named.
    let bell = host.ok(&["list", "notifications", "--json"]);
    let wanted = format!(r#""terminal":{program},"link":"https://example.com/a","about":"From Terminal {program}""#);
    assert!(bell.contains(r#""title":"Sign in to GitHub again","body":"Your token expired","workspace":""#) && bell.contains(&wanted), "{bell}");
    assert!(!bell.contains(&format!(r#""workspace":"{workspace}""#)) && !bell.contains(&format!(r#""terminal":{other},"#)), "{bell}");
    assert!(!bell.contains("One too many"), "{bell}");
}
