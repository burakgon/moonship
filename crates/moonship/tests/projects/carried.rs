//! A conversation goes on on another computer with its code (0.52): the whole
//! way between two made-up ones over a real Bridge. Each has a home, a Core and
//! a stand-in Claude Code of its own, and no server is asked for anything.
use super::begin::{key, said_by_git};
use super::made_up::{claude, started};
use super::*;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Stdio};

/// A computer with Claude Code, which keeps each conversation by the folder it
/// is had in, as the real one does, and is trusted in this home.
fn computer() -> Host {
    let host = Host::new();
    claude(&host.0);
    fs::write(host.0.join("own-folders"), "").unwrap();
    fs::write(host.0.join(".claude.json"), {
        // Where it stands here, and where it is made there.
        let trusted = ["", "Orbit", "Developer/Orbit"].map(|folder| format!(r#"{:?}:{{"hasTrustDialogAccepted":true}}"#, host.0.join(folder).to_str().unwrap().trim_end_matches('/')));
        format!(r#"{{"projects":{{{}}}}}"#, trusted.join(","))
    }).unwrap();
    host
}

/// A project of `host`'s where not all is committed, of which no server has
/// anything, and its id.
fn work(host: &Host) -> (PathBuf, String) {
    let (orbit, project) = host.saved_repo();
    let write = |name: &str, text: &str| fs::write(orbit.join(name), text).unwrap();
    for (name, text) in [("app.txt", "one\n"), ("gone.txt", "gone\n"), (".gitignore", ".env\n")] {
        write(name, text);
    }
    git(&orbit, &["add", "."]);
    git(&orbit, &["commit", "--quiet", "-m", "App"]);
    // Staged, and changed again after that.
    write("app.txt", "one\ntwo\n");
    git(&orbit, &["add", "app.txt"]);
    write("app.txt", "one\ntwo\nthree\n");
    write("new.txt", "new\n");
    write(".env", "KEY=made-up\n");
    fs::remove_file(orbit.join("gone.txt")).unwrap();
    (orbit, project)
}

/// How the work in `folder` stands: its commits, what is changed and staged,
/// and the names that are Moonship's own while something is on its way.
fn stands(folder: &Path) -> [String; 5] {
    let git = |args: &[&str]| said_by_git(folder, args);
    [git(&["status", "--porcelain", "--branch"]), git(&["log", "--format=%H"]), git(&["diff", "--cached"]), git(&["diff"]), git(&["for-each-ref", "refs/moonship/carried"])]
}

/// A person's window on the chat of a Terminal.
struct Chat {
    relay: Child,
    lines: std::io::Lines<BufReader<std::process::ChildStdout>>,
    /// All it said so far.
    said: String,
}

impl Chat {
    fn of(host: &Host, terminal: &str) -> Chat {
        let mut relay = host.command(&["chat", "connect", terminal]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let lines = BufReader::new(relay.stdout.take().unwrap()).lines();
        let mut chat = Chat { relay, lines, said: String::new() };
        chat.says(r#"{"hello":1,"app":"test","last":40}"#);
        chat.until(|line| line.starts_with(r#"{"ready":true"#));
        chat
    }

    fn says(&mut self, line: &str) {
        let _ = writeln!(self.relay.stdin.as_mut().unwrap(), "{line}");
    }

    /// Whether it says what `wanted` takes before it ends the connection.
    fn until(&mut self, wanted: impl Fn(&str) -> bool) -> bool {
        for line in self.lines.by_ref().map_while(Result::ok) {
            self.said += &line;
            self.said.push('\n');
            if wanted(&line) {
                return true;
            }
        }
        false
    }

    #[track_caller]
    fn ask(&mut self, request: &str) -> String {
        self.says(&format!(r#"{{"key":"asked","do":{request}}}"#));
        assert!(self.until(|line| line.contains(r#""re":"asked""#)), "{}", self.said);
        self.said.lines().last().unwrap().to_owned()
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        let _ = self.relay.kill();
        let _ = self.relay.wait();
    }
}

/// What the chat of `terminal` says of itself to one that comes, once it says
/// what is `wanted`.
#[track_caller]
fn comes_to(host: &Host, terminal: &str, wanted: &str) -> String {
    let mut said = String::new();
    assert!(
        comes(|| {
            said = Chat::of(host, terminal).said.clone();
            said.contains(wanted) && said.contains(r#""phase":"quiet""#)
        }),
        "never {wanted}: {said}"
    );
    said
}

/// The Terminals of a computer.
fn terminals(host: &Host) -> usize {
    host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count()
}

/// The conversation of Terminal `from` of the computer `on`, to go on on `to`.
fn order(on: &str, from: &str, to: &str, more: &str) -> String {
    format!(r#"{{"from":{{"on":"{on}","terminal":{from}}},"to":{{"on":"{to}"}}{more}}}"#)
}

/// Where it went, as the one it left says it: what its state has of that.
fn went(said: &str) -> &str {
    said.rsplit_once(r#""carried":{"#).unwrap_or_else(|| panic!("{said}")).1.split_once('}').unwrap().0
}

#[test]
fn a_chat_goes_on_on_a_computer_that_has_none_of_its_project_with_all_no_server_has_and_comes_back() {
    let (there, here) = (computer(), computer());
    let (orbit, project) = work(&here);
    here.bridge_to(&there);
    here.ok(&["projects", "share", &project, "Parser", "--agent", "chat:claude", "--task", "Mend the parser"]);
    comes_to(&here, "1", "You said: Mend the parser");
    let before = stands(&orbit);
    let to = order("", "1", "studio", r#","private":[".env"]"#);
    let look = here.ok(&["projects", "carry-look", &to]);
    assert!(look.contains(r#""agent":"claude""#) && look.contains(r#""branch":"main""#) && look.contains(r#""commits":2,"changed":3,"private":[{"path":".env","size":12}]"#), "{look}");
    assert!(look.contains(r#""place":{"how":"made","name":"Orbit","folder":"~/"#) && !look.contains(r#""why""#) && !look.contains("tips"), "{look}");
    assert_eq!((terminals(&there), stands(&orbit)), (0, before.clone()), "nothing is done by a look");
    assert_eq!(here.ok(&["projects", "carry", &key(1), &to]), r#"{"version":1}"#);
    let said = comes_to(&here, "1", r#""carried":{"to":"studio","of":"computer","profile":"claude""#);
    let session = field(went(&said), "session");
    assert!(!went(&said).contains(r#""said""#), "all of it is there: {said}");
    // All of it is there as it was here, to the last byte, and here nothing is
    // another.
    let list = there.ok(&["projects", "list"]);
    let folder = PathBuf::from(field(&list, "folder"));
    assert_eq!((field(&list, "project"), stands(&folder)), ("Orbit", before.clone()), "{list}");
    assert_eq!(stands(&orbit), before);
    for name in ["app.txt", "new.txt", ".env"] {
        assert_eq!(fs::read(folder.join(name)).unwrap(), fs::read(orbit.join(name)).unwrap(), "{name}");
    }
    assert!(list.contains(r#""terminals":[1]"#), "{list}");
    // The stand-in keeps what it was told and not what it said to that.
    let talk = comes_to(&there, "1", "Mend the parser");
    assert!(talk.contains(r#""account","computer"]"#), "{talk}");
    // The same press again is that one.
    assert_eq!(here.ok(&["projects", "carry", &key(1), &to]), r#"{"version":1}"#);
    assert_eq!(terminals(&there), 1);
    let left = fs::read_dir(there.0.join("state/restore.projects.carries").join(key(1))).unwrap().flatten().map(|one| one.file_name().into_string().unwrap()).filter(|name| ["told", "talk", "code", "unpacked"].contains(&name.as_str()));
    assert_eq!(left.collect::<Vec<_>>(), Vec::<String>::new());

    // Work goes on there, and comes back into the folder it left, where nobody
    // did anything since.
    let mut chat = Chat::of(&there, "1");
    chat.ask(r#""send","text":"writes app.txt four","when":"now""#);
    drop(chat);
    until(|| fs::read_to_string(folder.join("app.txt")).is_ok_and(|text| text == "four\n"));
    // That computer's own program goes on with it there, begun by that message.
    let its = started(&there.0);
    let line = its.lines().find(|line| line.contains(&format!("--resume {session}"))).unwrap_or_else(|| panic!("{session}: {its}"));
    assert!(line.ends_with(&format!("in {}", folder.canonicalize().unwrap().display())) && line.contains("-p "), "{its}");
    assert_eq!(its.matches(session).count(), 1, "{its}");
    git(&folder, &["add", "app.txt"]);
    git(&folder, &["commit", "--quiet", "-m", "From the studio"]);
    comes_to(&there, "1", "You said: writes app.txt four");
    let stood = stands(&folder);
    let rows = |host: &Host| host.ok(&["projects", "list"]).matches(r#""folder":""#).count();
    let had = rows(&here);
    let back = order("studio", "1", "", "");
    let look = here.ok(&["projects", "carry-look", &back]);
    assert!(look.contains(r#""place":{"how":"in","name":"Orbit","folder":"~/Orbit"}"#), "{look}");
    here.ok(&["projects", "carry", &key(2), &back]);
    let said = comes_to(&there, "1", r#""carried":{"to":""#);
    let again = field(went(&said), "session");
    assert_eq!(stands(&orbit), stood);
    assert_eq!(fs::read_to_string(orbit.join("app.txt")).unwrap(), "four\n");
    assert!(![session, ""].contains(&again));
    assert!(comes_to(&here, "2", "writes app.txt four").contains("Mend the parser"));
    Chat::of(&here, "2").ask(r#""send","text":"hello again","when":"now""#);
    comes_to(&here, "2", "You said: hello again");
    let its = started(&here.0);
    assert!(its.contains(&format!("--resume {again}")), "{again}: {its}");
    // No branch and no folder came of it.
    assert_eq!((said_by_git(&orbit, &["branch", "--format=%(refname:short)"]).as_str(), rows(&here)), ("main", had), "{}", here.ok(&["projects", "list"]));
}

#[test]
fn a_conversation_goes_into_the_folder_that_has_its_branch_and_beside_it_where_that_has_other_work() {
    let (there, here) = (computer(), computer());
    let (orbit, project) = work(&here);
    // The other has the project already, an older state of it.
    let theirs = there.0.join("code/Orbit");
    fs::create_dir(there.0.join("code")).unwrap();
    git(&there.0, &["clone", "--quiet", orbit.to_str().unwrap(), theirs.to_str().unwrap()]);
    git(&theirs, &["remote", "remove", "origin"]);
    git(&theirs, &["reset", "--quiet", "--hard", "HEAD~1"]);
    there.ok(&["projects", "add", theirs.to_str().unwrap()]);
    here.bridge_to(&there);
    here.ok(&["projects", "share", &project, "Parser", "--agent", "claude"]);
    until(|| here.ok(&["read", "1"]).contains("Stand-in Claude Code in a terminal"));
    here.ok(&["write", "1", "hello from here\r"]);
    until(|| here.ok(&["read", "1"]).contains("answered"));
    let to = order("", "1", "studio", "");
    let look = here.ok(&["projects", "carry-look", &to]);
    assert!(look.contains(r#""place":{"how":"in","name":"Orbit","folder":"~/code/Orbit"}"#), "{look}");
    here.ok(&["projects", "carry", &key(1), &to]);
    let said = comes_to(&here, "1", r#""carried":{"to":"studio""#);
    // The key stayed, and is named.
    assert!(!went(&said).contains("could not be written"), "{said}");
    let session = field(went(&said), "session").to_owned();
    assert_eq!(stands(&theirs), stands(&orbit));
    assert!(!theirs.join(".env").exists());
    // In its own program there, as it was had here.
    until(|| there.ok(&["read", "1"]).contains("Stand-in Claude Code in a terminal"));
    let its = started(&there.0);
    let line = its.lines().find(|line| line.contains(&session)).unwrap();
    assert!(!line.contains("-p ") && line.ends_with(&format!("in {}", theirs.display())), "{its}");

    // They go on there with work of their own: the next to come is beside it.
    git(&theirs, &["add", "."]);
    git(&theirs, &["commit", "--quiet", "-m", "Work of the studio"]);
    let stood = stands(&theirs);
    here.ok(&["projects", "carry", &key(2), &to]);
    let said = comes_to(&here, "1", "main has other work on that computer, so it continues on main-2.");
    assert_ne!(field(went(&said), "session"), session);
    assert_eq!(stands(&theirs), stood);
    let list = there.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains("main-2")).unwrap_or_else(|| panic!("{list}"));
    let beside = PathBuf::from(field(row, "folder"));
    assert_ne!(beside, theirs);
    assert_eq!(stands(&beside)[1..4], stands(&orbit)[1..4]);
    assert_eq!(said_by_git(&beside, &["branch", "--show-current"]), "main-2");
    assert!(row.contains(r#""terminals":[2]"#), "{list}");
}

#[test]
fn why_one_cannot_go_on_there_is_said_before_anything_is_done() {
    let (there, here) = (computer(), computer());
    let (orbit, project) = work(&here);
    here.bridge_to(&there);
    here.ok(&["projects", "share", &project, "Parser", "--agent", "chat:claude", "--task", "Mend the parser"]);
    comes_to(&here, "1", "You said: Mend the parser");
    let to = order("", "1", "studio", "");
    let says = |to: &str, why: &str| {
        let look = here.run(&["projects", "carry-look", to]);
        let look = String::from_utf8_lossy(if look.status.success() { &look.stdout } else { &look.stderr }).into_owned();
        assert!(look.contains(why), "{look}");
        let refused = here.fails(&["projects", "carry", &key(9), to]);
        assert!(refused.contains(why), "{refused}");
        // What was not begun under a key is not what the next press gets.
        let _ = fs::remove_file(here.0.join("state/restore.projects.ways").join(key(9)));
    };
    says(&order("", "1", "nowhere", ""), "nowhere does not answer. Look whether it is connected.");
    says(&order("", "7", "studio", ""), "Terminal 7 holds no chat.");
    fs::write(orbit.join(".git/MERGE_HEAD"), said_by_git(&orbit, &["rev-parse", "HEAD"])).unwrap();
    says(&to, "Finish or abort the merge or rebase here first.");
    fs::remove_file(orbit.join(".git/MERGE_HEAD")).unwrap();
    fs::remove_file(there.0.join(".local/bin/claude")).unwrap();
    says(&to, "Claude Code is not installed there.");
    assert_eq!(terminals(&there), 0);
    assert!(there.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
    assert!(!Chat::of(&here, "1").said.contains(r#""carry":{"#));
}
