//! A start that makes what it goes into first: each once for its key,
//! exactly where it was shown, and with nothing in it that is not the
//! person's.
use super::*;
use std::fs;
use std::path::Path;

/// Written down for an agent of the lab, and then it waits as one.
pub const RECORD: &str = r#"#!/bin/sh
set -eu
printf '%s\0' "$@" >> "$HOME/$MOONSHIP_TERMINAL.args"
pwd > "$HOME/$MOONSHIP_TERMINAL.ready"
exec /bin/cat
"#;

/// A key of the test's own, another for each `n`.
pub fn key(n: u32) -> String {
    format!("{n:032x}")
}

/// The person has a name for Git here.
pub fn named(host: &Host) {
    fs::write(host.0.join(".gitconfig"), "[user]\n\tname = Ada\n\temail = ada@example.com\n").unwrap();
}

/// What a Git says of a folder.
pub fn said_by_git(folder: &Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git").arg("-C").arg(folder).args(args).env_clear().output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}

#[test]
fn a_new_project_has_git_an_empty_first_commit_and_nothing_of_ours_in_it() {
    let host = Host::new();
    named(&host);
    // The person signs what they commit, and has a hook that refuses all.
    let hooks = host.0.join("hooks");
    fs::create_dir(&hooks).unwrap();
    host.install("hooks/pre-commit", "#!/bin/sh\nexit 1\n");
    host.install("hooks/commit-msg", "#!/bin/sh\nexit 1\n");
    let config = fs::read_to_string(host.0.join(".gitconfig")).unwrap();
    fs::write(host.0.join(".gitconfig"), format!("{config}[commit]\n\tgpgsign = true\n[gpg]\n\tprogram = /bin/false\n[core]\n\thooksPath = {}\n[init]\n\tdefaultBranch = trunk\n", hooks.display())).unwrap();
    let folder = host.0.join("Developer/apps/hava-durumu");
    let order = format!(r#"{{"kind":"new","folder":"{}","title":"Hava Durumu"}}"#, folder.display());
    let made = host.ok(&["projects", "begin", &key(1), &order]);
    assert!(made.contains(r#""state":"there""#) && made.contains(r#""git":true"#) && made.contains(r#""commit":true"#) && !made.contains("warning") && !made.contains("terminal"), "{made}");
    assert_eq!((field(&made, "key"), field(&made, "folder")), (key(1).as_str(), folder.to_str().unwrap()));
    // Nothing is in it: what starts a project refuses a folder that has
    // something. And no `.env` is committed by accident.
    assert_eq!(fs::read_dir(&folder).unwrap().flatten().map(|entry| entry.file_name()).collect::<Vec<_>>(), [".git"]);
    assert_eq!(said_by_git(&folder, &["log", "--format=%s|%an|%G?", "--shortstat"]), "Begin Hava Durumu|Ada|N");
    assert_eq!(said_by_git(&folder, &["branch", "--show-current"]), "trunk");
    fs::write(folder.join(".env"), "KEY=1\n").unwrap();
    fs::write(folder.join(".env.example"), "KEY=\n").unwrap();
    assert_eq!(said_by_git(&folder, &["status", "--porcelain"]), "?? .env.example");
    // It is called what the person typed, by its own row.
    let list = host.ok(&["projects", "list"]);
    assert_eq!((field(&list, "id"), field(&list, "project")), (field(&made, "id"), "Hava Durumu"), "{list}");
    // The next one goes beside it.
    assert!(host.ok(&["projects", "places"]).contains(&format!(r#""usual":"{}""#, folder.parent().unwrap().display())));
}

#[test]
fn a_key_makes_its_project_once_however_often_it_is_asked() {
    let host = Host::new();
    named(&host);
    host.install("bin/claude", RECORD);
    let folder = host.0.join("orbit");
    let order = format!(r#"{{"kind":"new","folder":"{}","start":{{"agent":"claude","words":"Draw the orbit"}}}}"#, folder.display());
    // Both at the same moment, as where the answer did not come in time.
    host.ok(&["layout"]);
    let said: Vec<String> = std::thread::scope(|scope| (0..4).map(|_| scope.spawn(|| host.ok(&["projects", "begin", &key(7), &order]))).collect::<Vec<_>>().into_iter().map(|one| one.join().unwrap()).collect());
    assert!(said.iter().all(|one| *one == said[0]), "{said:?}");
    let terminal = integer(&said[0], "terminal");
    until(|| host.0.join(format!("{terminal}.ready")).is_file());
    assert_eq!(fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap(), "--\0Draw the orbit\0");
    // Also after the Core began anew, and with other words beside the key.
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "begin", &key(7), "{}"]), said[0]);
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "begin", &key(7), &order]), said[0]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!((list.matches(r#""folder":"#).count(), list.matches("Draw the orbit").count()), (2, 1), "{list}");
    assert_eq!(said_by_git(&folder, &["rev-list", "--count", "HEAD"]), "1");
    // Another press is another start, and says why it makes nothing.
    assert_eq!(host.fails(&["projects", "begin", &key(8), &order]).trim_end(), "moonship: ~/orbit is a project already.");
    assert_eq!(host.fails(&["projects", "begin", "7", &order]).trim_end(), "moonship: A start is named by a key of 32 hexadecimal digits.");
}

#[test]
fn a_new_project_is_made_exactly_where_it_was_shown_or_the_reason_is_said() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::new();
    named(&host);
    let begin = |n: u32, folder: &str, start: &str| {
        let order = format!(r#"{{"kind":"new","folder":"{folder}"{start}}}"#);
        host.fails(&["projects", "begin", &key(n), &order]).trim_end().to_owned()
    };
    fs::create_dir_all(host.0.join("taken")).unwrap();
    fs::write(host.0.join("a-file"), "").unwrap();
    let shut = host.0.join("shut");
    fs::create_dir(&shut).unwrap();
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o500)).unwrap();
    for (n, folder, why) in [
        (1, "~/taken", "~/taken is there already."),
        (2, "~/a-file", "~/a-file is there already."),
        (3, "~/shut/orbit", "Nothing can be written in ~/shut."),
        (4, "~/a-file/orbit", "~/a-file is no folder."),
        (5, "orbit", "Name a folder from / or from ~, as ~/Developer/orbit."),
    ] {
        assert_eq!(begin(n, folder, ""), format!("moonship: {why}"));
    }
    // An agent that cannot start leaves nothing behind.
    assert_eq!(begin(6, "~/none", r#","start":{"agent":"codex","words":"Hello"}"#), "moonship: That agent is no longer installed. Choose another.");
    assert!(!host.0.join("none").exists() && !host.0.join("shut/orbit").exists());
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!host.ok(&["projects", "list"]).contains(r#""folder":"#));
    // What was refused is asked anew with the same key: nothing was made.
    fs::remove_dir(host.0.join("taken")).unwrap();
    let made = host.ok(&["projects", "begin", &key(1), r#"{"kind":"new","folder":"~/taken"}"#]);
    assert_eq!(field(&made, "folder"), host.0.join("taken").to_str().unwrap());
}

#[test]
fn without_a_name_for_git_or_without_git_the_folder_is_there_all_the_same() {
    let host = Host::new();
    // Where the computer's own name would do for one, as on a Mac, Git is told
    // not to make one up.
    fs::write(host.0.join(".gitconfig"), "[user]\n\tuseConfigOnly = true\n").unwrap();
    let made = host.ok(&["projects", "begin", &key(1), r#"{"kind":"new","folder":"~/orbit"}"#]);
    assert!(made.contains(r#""git":true,"commit":false"#) && made.contains(r#""warning":"Made without a first commit: Git needs your name and email."#), "{made}");
    assert!(host.0.join("orbit/.git").is_dir());
    let out = host.command(&["projects", "begin", &key(2), r#"{"kind":"new","folder":"~/notes"}"#]).env("MOONSHIP_TEST_WITHOUT_GIT", "1").output().unwrap();
    let made = String::from_utf8(out.stdout).unwrap();
    assert!(made.contains(r#""git":false,"commit":false"#) && made.contains(r#""warning":"Made without Git, which is not on this computer"#), "{made}");
    assert_eq!(fs::read_dir(host.0.join("notes")).unwrap().count(), 0);
    assert!(host.ok(&["projects", "list"]).contains(host.0.join("notes").to_str().unwrap()));
}

#[test]
fn a_folder_that_is_there_becomes_a_project_and_the_start_goes_into_it() {
    let host = Host::new();
    host.install("bin/claude", RECORD);
    let repo = host.repo();
    fs::create_dir(repo.join("src")).unwrap();
    let order = format!(r#"{{"kind":"add","folder":"{}","place":"branch","start":{{"agent":"","name":"Look"}}}}"#, repo.display());
    let made = host.ok(&["projects", "begin", &key(1), &order]);
    assert!(made.contains(r#""state":"there""#) && !made.contains(r#""git""#), "{made}");
    let list = host.ok(&["projects", "list"]);
    assert!(integer(&made, "terminal") > 0 && list.contains(r#""name":"Look""#), "{made} {list}");
    assert_ne!(host.ok(&["projects", "list"]).matches(r#""folder":"#).count(), 1);
    // One that is a project by now is no reason: the start goes there. With
    // nothing to tell it by it is one more of the project's own row.
    let order = format!(r#"{{"kind":"add","folder":"{}/src","start":{{"agent":""}}}}"#, repo.display());
    let first = host.ok(&["projects", "begin", &key(2), &order]);
    let second = host.ok(&["projects", "begin", &key(3), &order]);
    assert_eq!((field(&first, "id"), field(&first, "folder")), (field(&made, "id"), repo.to_str().unwrap()));
    let rows = list.matches(r#""folder":"#).count();
    let list = host.ok(&["projects", "list"]);
    let both = format!(r#""terminals":[{},{}]"#, integer(&first, "terminal"), integer(&second, "terminal"));
    assert!(list.contains(&both) && list.matches(r#""folder":"#).count() == rows, "{both} {list}");
    assert_eq!(host.fails(&["projects", "begin", &key(4), r#"{"kind":"add","folder":"~/gone"}"#]).trim_end(), "moonship: ~/gone is not there any more.");
}

/// A home whose dotfiles are in Git has a `.git` over all that lies in it, and
/// so may the folder of one's projects: a folder that a person adds there is a
/// project itself, as it is, and the one around it is none by that, as nobody
/// named it. Any other repository is what is added with a folder of it, and
/// that is said before.
#[test]
fn a_folder_is_added_itself_where_only_the_git_of_a_home_is_around_it() {
    let host = Host::new();
    let home = host.0.clone();
    host.install("bin/claude", RECORD);
    for folder in ["notes", "Documents/letters", "Developer/orbit", "acme/docs", "more"] {
        fs::create_dir_all(home.join(folder)).unwrap();
    }
    for folder in ["", "Developer", "acme"] {
        git(&home.join(folder), &["init", "--quiet", "-b", "main"]);
    }
    host.ok(&["projects", "settings", "all", "projects", "~/Developer"]);
    let adds = |folder: &str| host.ok(&["projects", "check", &format!("~/{folder}")]).split_once(r#""adds":"#).map(|(_, adds)| field(adds, "root").to_owned());
    let at = |folder: &str| home.join(folder).to_str().unwrap().trim_end_matches('/').to_owned();
    let add = |n: u32, folder: &str| {
        let made = host.ok(&["projects", "begin", &key(n), &format!(r#"{{"kind":"add","folder":"~/{folder}","start":{{"agent":"claude","words":"Look"}}}}"#)]);
        let ready = home.join(format!("{}.ready", integer(&made, "terminal")));
        until(|| fs::read_to_string(&ready).is_ok_and(|said| said.ends_with('\n')));
        // The list has it by the folder that its start is in.
        assert_eq!(fs::read_to_string(ready).unwrap().trim_end(), field(&made, "folder"), "{made}");
        field(&made, "folder").to_owned()
    };
    let is_project = |folder: &str| host.ok(&["projects", "list"]).contains(&format!(r#""folder":"{}""#, at(folder)));
    for (n, folder) in [(1, "notes"), (2, "Developer/orbit")] {
        assert_eq!((adds(folder), add(n, folder)), (None, at(folder)));
        assert!(is_project(folder) && !home.join(folder).join(".git").exists());
    }
    assert_eq!((adds("acme/docs"), add(3, "acme/docs")), (Some(at("acme")), at("acme")));
    assert!(!is_project("") && !is_project("Developer") && !is_project("acme/docs"), "{}", host.ok(&["projects", "list"]));
    // The home is one where a person says so, and that is no reason either.
    host.ok(&["projects", "add", "~"]);
    assert!(is_project(""));
    assert_eq!(add(4, "Documents/letters"), at("Documents/letters"));
    host.ok(&["projects", "add", "~/more"]);
    assert!(is_project("more"));
}

/// Such a project stays one by itself: what is opened in its folder is its
/// own, with its variables, and has no branches, which would be the home's.
#[test]
fn a_project_without_git_in_a_home_with_it_is_no_part_of_that_one() {
    let host = Host::new();
    let home = host.0.clone();
    let (notes, letters) = (home.join("notes"), home.join("letters"));
    [&notes, &letters].iter().for_each(|folder| fs::create_dir(folder).unwrap());
    git(&home, &["init", "--quiet", "-b", "main"]);
    git(&home, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
    let made = host.ok(&["projects", "begin", &key(1), r#"{"kind":"add","folder":"~/notes"}"#]);
    host.ok(&["projects", "settings", notes.to_str().unwrap(), "variable", "SHELF=second"]);
    let script = r#"printf %s "${SHELF-none}" > "$HOME/told.p"; mv "$HOME/told.p" "$HOME/told"; exec cat"#;
    assert!(host.command(&["open", "--", "/bin/sh", "-c", script]).current_dir(&notes).output().unwrap().status.success());
    until(|| home.join("told").exists());
    assert_eq!(fs::read_to_string(home.join("told")).unwrap(), "second");
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""terminals":[1]"#) && list.ends_with(r#""temps":[]}"#), "{list}");
    let refused = host.fails(&["projects", "create", field(&made, "id"), "Fix"]);
    assert_eq!(refused.trim_end(), "moonship: New workspaces need a Git checkout. This folder can still open in a terminal.");
    assert_eq!(said_by_git(&home, &["worktree", "list"]).lines().count(), 1);
    // One without a project there is kept as itself in the same way.
    let temp = host.command(&["projects", "temp"]).current_dir(&letters).output().unwrap();
    let id = field(&String::from_utf8(temp.stdout).unwrap(), "id").to_owned();
    let kept = host.ok(&["projects", "keep", &id]);
    let (_, row) = kept.split_once(&format!(r#"{{"id":"{id}""#)).unwrap();
    assert_eq!(field(row, "folder"), letters.to_str().unwrap(), "{kept}");
    assert_eq!(kept.matches(r#""folder":"#).count(), 2, "{kept}");
}

#[test]
fn new_on_the_command_line_makes_the_same_project() {
    let host = Host::new();
    named(&host);
    // A .gitignore named by a window of before changes nothing.
    let made = host.ok(&["projects", "new", "Hava Durumu", "~/Developer", "--ignore", "node"]);
    let folder = host.0.join("Developer/hava-durumu");
    assert_eq!(field(&made, "folder"), folder.to_str().unwrap());
    assert!(made.contains(r#""committed":true"#) && made.contains(r#""note":"""#), "{made}");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    assert_eq!(field(&host.ok(&["projects", "list"]), "project"), "Hava Durumu");
    assert_eq!(host.fails(&["projects", "new", "Hava durumu", "~/Developer"]).trim_end(), "moonship: ~/Developer/hava-durumu is a project already.");
    fs::create_dir(host.0.join("Developer/notes")).unwrap();
    assert_eq!(host.fails(&["projects", "new", "Notes", "~/Developer"]).trim_end(), "moonship: ~/Developer/notes is there already. Choose another name, or add that folder as it is.");
}
