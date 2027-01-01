//! Each workspace with a folder of its own has ten ports: through the real
//! CLI, Core and Keeper, with servers of the test's own. Several tests give
//! ports on one computer at once, so none says which number comes first.
use super::*;
use std::net::TcpListener;
use std::path::Path;

/// What a Terminal says of its ports: `PORT`, `MOONSHIP_PORT` and
/// `CONDUCTOR_PORT`, a dash where one is not set.
const TELL: &str = r#"printf '%s %s %s' "${PORT--}" "${MOONSHIP_PORT--}" "${CONDUCTOR_PORT--}""#;
const NONE: &str = "- - -";

/// A program that listens on a port of this computer until it is stopped.
const SERVES: &str = "import socket,sys,time\ns=socket.socket()\ns.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind(('127.0.0.1',int(sys.argv[1])))\ns.listen(5)\nprint('serving',flush=True)\ntime.sleep(600)";

/// One test with a server on a port of its workspace at a time, here and in
/// the window's own tests, which has this turn as well: two Cores that do not
/// know of each other give their first workspaces the same ten.
fn turn() -> std::fs::File {
    let turn = std::fs::File::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/desktop/ports.rs")).unwrap();
    turn.lock().unwrap();
    turn
}

/// The file a Terminal wrote what it was asked into, once it is whole.
fn read(file: &Path) -> String {
    until(|| file.exists());
    let said = std::fs::read_to_string(file).unwrap();
    std::fs::remove_file(file).unwrap();
    said
}

/// What a new Terminal in `folder` is told, opened from an environment that
/// has `with` in it.
fn told_in(host: &Host, folder: &Path, with: &[(&str, &str)]) -> String {
    let file = host.0.join("told");
    let script = format!("{TELL} > '{0}.partial'; mv '{0}.partial' '{0}'", file.display());
    let out = host.command(&["open", "--", "/bin/sh", "-c", &script]).current_dir(folder).envs(with.iter().copied()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    read(&file)
}

fn told(host: &Host, folder: &Path) -> String {
    told_in(host, folder, &[])
}

/// What the three say where nothing of the person's does.
fn all(first: u64) -> String {
    format!("{first} {first} {first}")
}

/// The row of the workspace called `name`: its id, its folder and its
/// first port, where it has one.
fn row(host: &Host, name: &str) -> (String, PathBuf, Option<u64>) {
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("{list}"));
    (row[..32].to_owned(), PathBuf::from(field(row, "folder")), row.contains(r#""port":"#).then(|| integer(row, "port")))
}

fn made(host: &Host, main: &str, name: &str) -> (String, PathBuf, u64) {
    host.ok(&["projects", "create", main, name]);
    let (id, folder, first) = row(host, name);
    (id, folder, first.unwrap())
}

#[test]
fn each_workspace_has_ten_ports_of_its_own_and_the_same_after_a_restart() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let (one, two) = (made(&host, &main, "One"), made(&host, &main, "Two"));
    for (_, folder, first) in [&one, &two] {
        assert!((20000..32000).contains(first) && first % 10 == 0, "{first}");
        assert_eq!(told(&host, folder), all(*first));
    }
    assert_ne!(one.2, two.2);
    assert!(host.ok(&["projects", "list"]).contains(r#""ports":true"#));
    // The project's own folder keeps the ports its servers always had, and
    // so does work without a project, though it is in a workspace's folder.
    assert_eq!(told(&host, &repo), NONE);
    assert_eq!(row(&host, "main").2, None);
    let temp = host.ok(&["projects", "temp", one.1.to_str().unwrap()]);
    let file = host.0.join("temp");
    host.ok(&["write", &integer(&temp, "terminal").to_string(), &format!("{TELL} > '{0}.p'; mv '{0}.p' '{0}'\r", file.display())]);
    assert_eq!(read(&file), NONE);
    // An update, and then a restart of the computer.
    host.ok(&["handoff"]);
    assert_eq!((told(&host, &one.1), told(&host, &two.1)), (all(one.2), all(two.2)));
    host.ok(&["shutdown"]);
    assert_eq!((told(&host, &two.1), told(&host, &one.1)), (all(two.2), all(one.2)));
}

#[test]
fn a_workspace_made_before_there_were_ports_gets_them_with_its_next_terminal() {
    let host = Host::new();
    let (repo, _) = host.saved_repo();
    // A checkout the person made themselves, and added.
    let folder = host.0.join("Side");
    git(&repo, &["worktree", "add", "--quiet", "-b", "side", folder.to_str().unwrap()]);
    let added = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    assert!(added.contains(r#""ports":true"#) && !added.contains(r#""port":"#), "{added}");
    let first = told(&host, &folder);
    assert_eq!(Some(first), row(&host, "side").2.map(all));
    // A folder without Git is a project's own.
    let plain = host.0.join("Notes");
    std::fs::create_dir(&plain).unwrap();
    assert_eq!(told(&host, &plain), NONE);
}

#[test]
fn a_port_the_person_says_wins_and_no_terminal_gets_another_ones() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let root = repo.to_str().unwrap();
    let (_, one, first) = made(&host, &main, "One");
    let (_, two, second) = made(&host, &main, "Two");
    let ours = format!("{first} {first}");
    // What the shell that opens a Terminal says itself.
    assert_eq!(told_in(&host, &one, &[("PORT", "4000")]), format!("4000 {ours}"));
    // What Moonship told the shell that asks is of that shell's workspace:
    // no other gets it, and the project's own folder none.
    let from = first.to_string();
    let env = [("PORT", from.as_str()), ("MOONSHIP_PORT", &from), ("CONDUCTOR_PORT", &from)];
    assert_eq!((told_in(&host, &two, &env), told_in(&host, &repo, &env)), (all(second), NONE.to_owned()));
    assert_eq!(told_in(&host, &repo, &[("PORT", "4000"), ("MOONSHIP_PORT", &from)]), "4000 - -");
    // The project's variables, in its own folder as well.
    host.ok(&["projects", "settings", root, "variable", "PORT=3000"]);
    assert_eq!((told(&host, &one), told(&host, &repo)), (format!("3000 {ours}"), "3000 - -".to_owned()));
    // An agent's own profile, before them.
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "[claude@work]\nenvironment = PORT=5000\n").unwrap();
    let file = host.0.join("agent");
    host.install("bin/claude", &format!("#!/bin/sh\n{TELL} > '{0}.p'; mv '{0}.p' '{0}'\nexec /bin/cat\n", file.display()));
    let open = |program: &str| {
        let out = host.command(&["open", "--", program]).current_dir(&one).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        read(&file)
    };
    assert_eq!(open("claude@work"), format!("5000 {ours}"));
    assert_eq!(open("claude"), format!("3000 {ours}"));
}

#[test]
fn a_ten_with_a_taken_port_goes_to_no_workspace_and_other_ports_can_be_asked_for() {
    let _turn = turn();
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let (id, folder, first) = made(&host, &main, "One");
    // Any port of the ten after it, at any address.
    let next = u16::try_from(first).unwrap() + 10;
    let taken = TcpListener::bind(("0.0.0.0", next + 7));
    let (_, _, second) = made(&host, &main, "Two");
    assert_ne!(second, u64::from(next));
    drop(taken);
    let ask = |args: &[&str]| host.ok(&[&["projects", "ports", &id], args].concat());
    assert_eq!(ask(&[]), format!(r#"{{"version":1,"port":{first},"inUse":[]}}"#));
    // A server in one of the Terminals, by its program and its Terminal.
    let server = host.ok(&["open", "--", "/usr/bin/python3", "-I", "-c", SERVES, &first.to_string()]);
    until(|| host.ok(&["read", &server]).contains("serving"));
    let said = ask(&[]).to_lowercase();
    assert!(said.starts_with(&format!(r#"{{"version":1,"port":{first},"inuse":[{{"port":{first},"program":"python"#)) && said.ends_with(&format!(r#""terminal":{server}}}]}}"#)), "{said}");
    // One of no Terminal, without: this very test.
    let own = TcpListener::bind(("127.0.0.1", u16::try_from(first).unwrap() + 3)).unwrap();
    let said = ask(&[]);
    let theirs = said.split(&format!(r#"{{"port":{},"#, first + 3)).nth(1).unwrap_or_else(|| panic!("{said}"));
    assert!(theirs.starts_with(r#""program":""#) && !theirs.contains("terminal"), "{said}");
    drop(own);
    // Other ports, from now on and after a restart; the old ones are given
    // last, so the next workspace has neither.
    let other = integer(&ask(&["other"]), "port");
    assert!(other != first && other != second);
    assert_eq!((row(&host, "One").2, told(&host, &folder)), (Some(other), all(other)));
    let (_, _, third) = made(&host, &main, "Three");
    assert!(![first, second, other].contains(&third));
    host.ok(&["shutdown"]);
    assert_eq!(told(&host, &folder), all(other));
    // The project's own folder has none, to tell or to change.
    assert_eq!(host.ok(&["projects", "ports", &main]), r#"{"version":1}"#);
    assert!(host.fails(&["projects", "ports", &main, "other"]).contains("This workspace has no ports of its own."));
    assert_eq!(told(&host, &repo), NONE);
}

#[test]
fn workspaces_that_share_a_folder_share_its_ports_and_the_last_one_frees_them() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let (one, folder, first) = made(&host, &main, "One");
    host.ok(&["projects", "share", &one, "Beside"]);
    let (beside, _, shared) = row(&host, "Beside");
    assert_eq!(shared, Some(first));
    // Of the project's own folder, none.
    host.ok(&["projects", "share", &main, "Here"]);
    assert_eq!(row(&host, "Here").2, None);
    let delete = |id: &str| {
        let key = field(&host.ok(&["projects", "delete", id]), "key").to_owned();
        host.ok(&["projects", "delete", id, &key]);
    };
    delete(&beside);
    assert_eq!((row(&host, "One").2, told(&host, &folder)), (Some(first), all(first)));
    let kept = |what: &[u8]| std::fs::read(host.0.join("state/restore.projects.ports")).unwrap().windows(what.len()).any(|bytes| bytes == what);
    assert!(kept(folder.to_str().unwrap().as_bytes()));
    // What runs before it goes has its ports and the project's variables,
    // whatever Terminal asks for it.
    let root = repo.to_str().unwrap();
    let file = host.0.join("before");
    host.ok(&["projects", "settings", root, "variable", "STAGE=test"]);
    host.ok(&["projects", "actions", root, "add", "Stop", &format!("{TELL} > '{0}'; printf ' %s' \"$STAGE\" >> '{0}'", file.display()), "--when", "deleting"]);
    let key = field(&host.ok(&["projects", "delete", &one]), "key").to_owned();
    let out = host.command(&["projects", "delete", &one, &key]).env("PORT", "20000").env("MOONSHIP_PORT", "20000").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(read(&file), format!("{} test", all(first)));
    // Its folder is forgotten, and the ten it had is not.
    assert!(!kept(folder.to_str().unwrap().as_bytes()) && kept(&u32::try_from(first).unwrap().to_le_bytes()));
}

#[test]
fn a_person_takes_the_ports_from_a_projects_workspaces_and_gives_them_back() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let root = repo.to_str().unwrap();
    let (id, folder, first) = made(&host, &main, "One");
    assert!(host.ok(&["projects", "settings", root]).contains(r#""ports":true"#));
    host.ok(&["projects", "settings", root, "ports", "off"]);
    assert_eq!((row(&host, "One").2, told(&host, &folder)), (None, NONE.to_owned()));
    assert_eq!(host.ok(&["projects", "ports", &id]), r#"{"version":1}"#);
    // Another project's keep theirs, and these come back as they were.
    host.ok(&["projects", "settings", root, "ports", "on"]);
    assert_eq!((row(&host, "One").2, told(&host, &folder)), (Some(first), all(first)));
}

/// What Codex is told as a conversation starts in `folder`, by the hook that
/// its server runs: outside the conversation's Terminal, with the environment
/// of another, which has `with` in it.
fn hooked(host: &Host, folder: &Path, with: &[(&str, &str)]) -> String {
    let out = host.command(&["hook", "codex"]).current_dir(folder).env("MOONSHIP_TERMINAL", "77").envs(with.iter().copied()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains("moonship open -- <command>"), "{said}");
    said
}

/// Where that environment is of another workspace's Terminal.
const ANOTHER: [(&str, &str); 2] = [("PORT", "20000"), ("MOONSHIP_PORT", "20000")];

fn its_ten(first: u64) -> String {
    format!("\nThis workspace has ten ports of its own, {first} to {}, so that its servers\nrun beside those of other workspaces. Your shell may not have them as PORT:\nstart a server with one, as `PORT={first} npm run dev` or with its own option.\n\n", first + 9)
}

/// A project with a workspace of its own, where Codex is told by its hook:
/// the project's folder, the workspace's and its first port.
fn with_codex(host: &Host) -> (PathBuf, PathBuf, u64) {
    let (repo, main) = host.saved_repo();
    let (_, folder, first) = made(host, &main, "One");
    host.ok(&["skill", "setup", "--agent", "codex"]);
    (repo, folder, first)
}

/// The commands of every Codex of a person run in the environment of one
/// server: what a workspace has is told to its conversation in words.
#[test]
fn codex_is_told_the_ports_of_the_workspace_it_starts_in_by_the_words_of_its_hook() {
    let host = Host::new();
    let (repo, folder, first) = with_codex(&host);
    std::fs::create_dir(folder.join("deep")).unwrap();
    for (folder, with) in [(&folder, &[][..]), (&folder.join("deep"), &[]), (&folder, &ANOTHER)] {
        let said = hooked(&host, folder, with);
        assert!(said.contains(&its_ten(first)), "{said}");
    }
    let own = hooked(&host, &repo, &[]);
    assert!(!own.contains("PORT"), "{own}");
    let own = hooked(&host, &repo, &ANOTHER);
    assert!(own.contains("\nYour shell's PORT is another workspace's. This folder has no ports of its own:\nstart a server without it, as `env -u PORT npm run dev`.\n\n"), "{own}");
}

/// What Codex is told where the person says a `PORT`, which wins there as in
/// a Terminal: a sign-in may come back to that one alone.
fn theirs(port: u16) -> String {
    format!("\nThe user's own PORT here is {port}. Your shell may not have it: start a server\nwith it, as `PORT={port} npm run dev`.\n\n")
}

#[test]
fn codex_is_told_the_port_of_its_projects_variables_wherever_its_server_began() {
    let host = Host::new();
    let (repo, folder, first) = with_codex(&host);
    host.ok(&["projects", "settings", repo.to_str().unwrap(), "variable", "PORT=3000"]);
    for (folder, with) in [(&folder, &[][..]), (&folder, &[("PORT", "3000")]), (&folder, &ANOTHER), (&repo, &ANOTHER)] {
        let said = hooked(&host, folder, with);
        assert!(said.contains(&theirs(3000)) && !said.contains(&first.to_string()), "{said}");
    }
    let own = hooked(&host, &repo, &[]);
    assert!(!own.contains("PORT"), "{own}");
}

#[test]
fn codex_is_told_no_port_where_its_commands_have_the_one_of_the_shells_own_files() {
    let host = Host::new();
    let (repo, folder, first) = with_codex(&host);
    let shells = [("PORT", "4000")];
    let said = hooked(&host, &folder, &shells);
    assert!(!said.contains("PORT"), "{said}");
    host.ok(&["projects", "settings", repo.to_str().unwrap(), "variable", "PORT=3000"]);
    let said = hooked(&host, &folder, &shells);
    assert!(!said.contains("PORT"), "{said}");
    host.ok(&["projects", "settings", repo.to_str().unwrap(), "variable", "PORT"]);
    // Another project may have given it to the Terminal the server began in.
    let notes = host.0.join("Notes");
    std::fs::create_dir(&notes).unwrap();
    host.ok(&["projects", "add", notes.to_str().unwrap()]);
    host.ok(&["projects", "settings", notes.to_str().unwrap(), "variable", "PORT=4000"]);
    let said = hooked(&host, &folder, &shells);
    assert!(said.contains(&its_ten(first)), "{said}");
}

#[test]
fn codex_is_told_the_port_of_the_profile_its_terminal_was_started_through() {
    let host = Host::new();
    let (repo, folder, first) = with_codex(&host);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "[codex@work]\nenvironment = PORT=5000\n").unwrap();
    // Its hook runs in the environment of a server that knows of no profile.
    let file = host.0.join("agent");
    host.install("bin/codex", &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo codex-cli 0.179.0 && exit\nenv -u PORT -u MOONSHIP_PROFILE_KEEP \"$MOONSHIP_EXE\" hook codex > '{0}.p'; mv '{0}.p' '{0}'\nexec /bin/cat\n", file.display()));
    let open = |program: &str| {
        let out = host.command(&["open", "--", program]).current_dir(&folder).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        read(&file)
    };
    let (work, usual) = (open("codex@work"), open("codex"));
    assert!(work.contains(&theirs(5000)), "{work}");
    assert!(usual.contains(&its_ten(first)), "{usual}");
    // Before the project's, as in the environment of any other agent.
    host.ok(&["projects", "settings", repo.to_str().unwrap(), "variable", "PORT=3000"]);
    let (work, usual) = (open("codex@work"), open("codex"));
    assert!(work.contains(&theirs(5000)) && usual.contains(&theirs(3000)), "{work}\n{usual}");
}

/// The setup runs before anything else in the Terminal of a new workspace.
#[test]
fn a_new_workspaces_setup_has_its_ports_and_so_does_the_action_that_starts_its_server() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let root = repo.to_str().unwrap();
    let (setup, dev) = (host.0.join("setup"), host.0.join("dev"));
    let into = |file: &Path| format!("{TELL} > '{0}.p'; mv '{0}.p' '{0}'", file.display());
    host.ok(&["projects", "setup", root, "--set", &into(&setup)]);
    host.ok(&["projects", "actions", root, "add", "Dev", &into(&dev)]);
    host.ok(&["projects", "create", &main, "One"]);
    let (_, folder, first) = row(&host, "One");
    let first = first.unwrap();
    assert_eq!(read(&setup), all(first));
    let list = host.ok(&["projects", "actions", root]);
    let dev_id = list.split(r#"{"id":""#).skip(1).find(|action| action.contains(r#""name":"Dev""#)).and_then(|action| action.split('"').next()).unwrap_or_else(|| panic!("{list}"));
    let out = host.command(&["open", "--", &format!("action:{dev_id}")]).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(read(&dev), all(first));
}
