//! New work in several repositories of a project at once, through the real
//! CLI, Core and Git: a worktree of each, made together and taken back
//! together, one more that joins, and a deletion of all of it.
use super::deletion::says;
use super::removed::{self, Frame};
use super::repositories::{add, asked, id_of, repository, row, rows};
use super::worktrees::{branch, filled, head, place, private, spoil, stands, text, why_not};
use super::*;
use std::fs;
use std::path::Path;

/// A project of `code/web` with `code/server` beside it, which a person
/// added.
pub(super) struct Two {
    pub host: Host,
    pub web: PathBuf,
    pub server: PathBuf,
    /// The id of the project's row, which its own repository goes by.
    pub row: String,
    pub other: String,
}

impl Two {
    pub fn new() -> Self {
        let host = Host::new();
        let (web, server) = (filled(&host, "code/web", "main"), filled(&host, "code/server", "develop"));
        let row = add(&host, &web);
        let other = join_in(&host, &web, &server);
        Self { host, web, server, row, other }
    }

    pub fn create(&self, name: &str, more: &[&str]) -> String {
        self.host.ok(&[&["projects", "create", &self.row, name], more].concat())
    }

    #[track_caller]
    fn refused(&self, name: &str, more: &[&str]) -> String {
        why_not(&self.host, &[&["projects", "create", &self.row, name], more].concat())
    }

    /// The folder of the work called `label`.
    pub fn place(&self, label: &str) -> PathBuf {
        place(&self.host, &self.row, label)
    }

    /// The row of the work whose agents start in `label`'s `web`.
    fn work(&self, label: &str) -> String {
        id_of(&self.host.ok(&["projects", "list"]), &self.place(label).join("web"))
    }

    /// Deletes `row` until its turn comes in `repository`, which another has,
    /// and `there` is so: it ends in that moment, as when the power goes.
    #[track_caller]
    fn cut_off(&self, row: &str, repository: &Path, there: impl Fn() -> bool) {
        let seen = self.host.ok(&["projects", "delete", row]);
        let turn = fs::File::open(repository.join(".git")).unwrap();
        turn.lock().unwrap();
        let mut worker = self.host.command(&["projects", "delete", row, field(&seen, "key")]).spawn().unwrap();
        until(|| there() || worker.try_wait().unwrap().is_some());
        worker.kill().unwrap();
        worker.wait().unwrap();
        assert!(there());
    }

    /// Neither has anything of a work: one worktree and one branch each, and
    /// no folder.
    #[track_caller]
    fn nothing_made(&self, but: &[&str]) {
        for (folder, own) in [(&self.web, "main"), (&self.server, "develop")] {
            assert_eq!(says(folder, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1, "{}", folder.display());
            let branches = says(folder, &["branch", "--format=%(refname:short)"]);
            let left: Vec<&str> = branches.lines().filter(|branch| *branch != own && !but.contains(branch)).collect();
            assert!(left.is_empty(), "{left:?} in {}", folder.display());
            assert!(!fs::read_to_string(folder.join(".git/config")).unwrap().contains("moonship"));
        }
        let place = self.place("x");
        let left = || fs::read_dir(place.parent().unwrap()).into_iter().flatten().flatten().map(|entry| entry.file_name()).collect::<Vec<_>>();
        // The files of a work that was deleted go after the answer.
        assert!(comes(|| left().is_empty()), "{:?}", left());
        assert_eq!(self.host.ok(&["projects", "list"]).matches(r#""stage":"#).count(), 1);
    }
}

/// The way to each repository that an answer tells, in its order.
fn ways(answer: &str) -> Vec<String> {
    answer.split(r#""at":""#).skip(1).map(|rest| rest.split('"').next().unwrap().to_owned()).collect()
}

/// Puts `folder` into the project at `root` as a person does: its id there.
pub(super) fn join_in(host: &Host, root: &Path, folder: &Path) -> String {
    field(&host.ok(&["projects", "repositories", root.to_str().unwrap(), "add", folder.to_str().unwrap()]), "added").to_owned()
}

#[test]
fn a_new_branch_stands_in_each_as_on_the_disk() {
    let two = Two::new();
    let before = ways(&two.host.ok(&["projects", "bases", &two.row]));
    let answer = two.create("Fix login", &[]);
    let place = two.place("fix-login");
    let (web, server) = (place.join("web"), place.join("server"));
    stands(&web, &two.web, "ms/fix-login", "main");
    stands(&server, &two.server, "ms/fix-login", "develop");
    let list = two.host.ok(&["projects", "list"]);
    let made = row(&list, &web);
    assert!(made.contains(r#""deletable":true"#) && made.contains(&format!(r#""place":"{}""#, place.display())) && made.contains(r#""name":"Fix login""#), "{made}");
    assert!(made.contains(r#""terminals":[1]"#), "its Terminal opened there: {made}");
    let id = id_of(&list, &web);
    let (_, parts) = made.split_once(r#""repositories":["#).unwrap();
    let other = field(parts.split_once("},{").unwrap().1, "id").to_owned();
    assert_eq!(
        answer,
        format!(
            concat!(
                r#"{{"version":1,"terminal":1,"name":"Fix login","head":"{0}","baseStatus":"local","workspace":"{2}","#,
                r#""repositories":[{{"id":"{2}","name":"web","head":"{0}","baseStatus":"local"}},{{"id":"{3}","name":"server","head":"{1}","baseStatus":"local"}}]}}"#
            ),
            head(&two.web), head(&two.server), id, other,
        )
    );
    // Where each stands is said before it is made, as the row says it then.
    assert_eq!(before, [".", "../server"]);
    assert_eq!(ways(parts), before);
    // Its id is good for what a workspace's is.
    fs::write(server.join("new.rs"), "one\n").unwrap();
    assert!(two.host.ok(&["projects", "ship", &id, "--repositories"]).contains(r#""files":1"#));

    // One inside another, and one beside both a folder further down.
    let host = Host::new();
    let (app, engine, tools) = (filled(&host, "code/app", "main"), filled(&host, "code/app/engine", "main"), filled(&host, "code/more/tools", "main"));
    let row_of = add(&host, &app);
    join_in(&host, &app, &engine);
    join_in(&host, &app, &tools);
    let before = ways(&host.ok(&["projects", "bases", &row_of]));
    host.ok(&["projects", "create", &row_of, "Fix login"]);
    let place = self::place(&host, &row_of, "fix-login");
    stands(&place.join("app"), &app, "ms/fix-login", "main");
    stands(&place.join("app/engine"), &engine, "ms/fix-login", "main");
    stands(&place.join("more/tools"), &tools, "ms/fix-login", "main");
    assert_eq!(before, [".", "engine", "../more/tools"]);
    assert_eq!(ways(&row(&host.ok(&["projects", "list"]), &place.join("app"))), before);
}

#[test]
fn a_work_of_a_folder_without_git_has_what_stands_beside_its_repositories() {
    let host = Host::new();
    let (api, web) = (filled(&host, "code/acme/api", "main"), filled(&host, "code/acme/web", "main"));
    let acme = host.0.join("code/acme");
    fs::write(acme.join("README.md"), "one\n").unwrap();
    fs::create_dir(acme.join("docs")).unwrap();
    fs::write(acme.join("docs/guide.md"), "two\n").unwrap();
    fs::create_dir(acme.join("assets")).unwrap();
    fs::File::create(acme.join("assets/film.mov")).unwrap().set_len((200 << 20) + 1).unwrap();
    let project = add(&host, &acme);
    let bases = host.ok(&["projects", "bases", &project]);
    assert!(bases.contains(r#""loose":["README.md","docs"],"large":["assets"]"#), "{bases}");
    assert!(bases.starts_with(r#"{"version":1,"name":"acme","#), "{bases}");
    assert_eq!(ways(&bases), ["api", "web"], "seen from above them");
    host.ok(&["projects", "create", &project, "Fix login"]);
    let place = place(&host, &project, "fix-login");
    stands(&place.join("api"), &api, "ms/fix-login", "main");
    stands(&place.join("web"), &web, "ms/fix-login", "main");
    assert_eq!(fs::read_to_string(place.join("docs/guide.md")).unwrap(), "two\n");
    assert!(!place.join("assets").exists());
    // Its agents start above them, and a change to a copy stays there.
    let made = row(&host.ok(&["projects", "list"]), &place);
    assert!(made.contains(r#""git":false"#) && made.contains(r#""terminals":[1]"#), "{made}");
    fs::write(place.join("README.md"), "changed\n").unwrap();
    assert_eq!(fs::read_to_string(acme.join("README.md")).unwrap(), "one\n");
}

#[test]
fn repositories_all_over_the_home_folder_stand_beside_each_other_by_their_names() {
    let host = Host::new();
    let (web, one, two) = (filled(&host, "web", "main"), filled(&host, "one/server", "main"), filled(&host, "two/server", "main"));
    let project = add(&host, &web);
    join_in(&host, &web, &one);
    join_in(&host, &web, &two);
    // Here they stand far apart, and in the work beside each other.
    assert_eq!(ways(&row(&host.ok(&["projects", "list"]), &web)), [".", "../one/server", "../two/server"]);
    assert_eq!(ways(&host.ok(&["projects", "bases", &project])), [".", "../server", "../server-2"]);
    let answer = host.ok(&["projects", "create", &project, "Fix login"]);
    let place = place(&host, &project, "fix-login");
    stands(&place.join("web"), &web, "ms/fix-login", "main");
    stands(&place.join("server"), &one, "ms/fix-login", "main");
    stands(&place.join("server-2"), &two, "ms/fix-login", "main");
    assert!(answer.contains(r#""name":"one/server""#) && answer.contains(r#""name":"two/server""#), "{answer}");
}

#[test]
fn a_name_that_one_has_is_passed_over_for_all() {
    let two = Two::new();
    git(&two.server, &["branch", "ms/fix-login"]);
    // A name a person wrote is theirs to change.
    let why = two.refused("Fix login", &[]);
    assert_eq!(why, "server has a branch ms/fix-login already. Write another name, or untick server.");
    assert_eq!(two.refused("Other", &["--branch", "MS/Fix-Login"]), why);
    git(&two.web, &["branch", "topic/deep"]);
    assert_eq!(two.refused("Other", &["--branch", "topic"]), "web has a branch topic/deep already. Write another name.");
    git(&two.web, &["branch", "-D", "topic/deep"]);
    two.nothing_made(&["ms/fix-login"]);
    // One that Moonship made of a task goes on to the next, in both.
    two.host.install("bin/codex", "#!/bin/sh\nexec /bin/cat\n");
    let answer = two.create("", &["--agent", "codex", "--task", "Fix login"]);
    assert_eq!(field(&answer, "name"), "Fix login 2");
    let place = two.place("fix-login-2");
    stands(&place.join("web"), &two.web, "ms/fix-login-2", "main");
    stands(&place.join("server"), &two.server, "ms/fix-login-2", "develop");
    assert!(!two.place("fix-login").exists());
    assert_eq!(says(&two.web, &["branch", "--list", "ms/fix-login"]), "");
}

#[test]
fn where_one_cannot_be_made_none_stays() {
    let two = Two::new();
    spoil(&two.server);
    let why = two.refused("Fix login", &[]);
    assert!(why.starts_with("server: Git could not make its folder") && why.ends_with(" Nothing was made."), "{why}");
    two.nothing_made(&[]);
    // Another Git holds the list of web's branches, so that the one made
    // there cannot go again: it is named, and its folder is gone.
    let held = two.web.join(".git/packed-refs.lock");
    fs::write(&held, "").unwrap();
    let why = two.refused("Fix login", &[]);
    assert!(why.starts_with("server: Git could not make its folder") && why.ends_with(". The branch ms/fix-login is still in web."), "{why}");
    assert!(!two.place("fix-login").exists());
    fs::remove_file(&held).unwrap();
    assert_eq!(two.refused("Fix login", &[]), "web has a branch ms/fix-login already. Write another name.");
    git(&two.web, &["branch", "--quiet", "-D", "ms/fix-login"]);
    two.nothing_made(&[]);
    // One without a commit takes no part, and says why where it is asked
    // for by name.
    let empty = two.host.0.join("code/empty");
    fs::create_dir(&empty).unwrap();
    git(&empty, &["init", "--quiet"]);
    let id = join_in(&two.host, &two.web, &empty);
    assert_eq!(two.refused("Fix login", &["--repositories", &id]), "empty: Make the first commit there to start branches.");
    let bases = two.host.ok(&["projects", "bases", &two.row]);
    assert!(bases.contains(r#""name":"empty","at":"../empty","ticked":false,"why":"Make the first commit there to start branches.""#), "{bases}");
    two.nothing_made(&[]);
}

#[test]
fn an_older_create_makes_every_ticked_one() {
    let two = Two::new();
    // As a phone of before asks: with the branch it listed, which is the
    // project's own repository's.
    let bases = two.host.ok(&["projects", "bases", &two.row]);
    two.create("From a phone", &["--base", field(&bases, "key")]);
    let place = two.place("from-a-phone");
    stands(&place.join("web"), &two.web, "ms/from-a-phone", "main");
    stands(&place.join("server"), &two.server, "ms/from-a-phone", "develop");

    // And by the binary picker of an earlier window on another computer.
    let here = Host::new();
    here.bridge_to(&two.host);
    let key = bytes_of(field(&bases, "key"));
    assert_eq!(picked(&here, &two.row, &two.web, "From a window", &key), (2, 2));
    let place = two.place("from-a-window");
    stands(&place.join("web"), &two.web, "ms/from-a-window", "main");
    stands(&place.join("server"), &two.server, "ms/from-a-window", "develop");
    // The kind of trouble is all that it can be told: the name is taken.
    assert_eq!(picked(&here, &two.row, &two.web, "From a window", &key), (0, 5));
}

/// What the binary picker over the Bridge of `here` answers for a new
/// branch: 2 with its Terminal, or 0 with the number of what went wrong.
fn picked(here: &Host, row: &str, folder: &Path, title: &str, key: &[u8]) -> (u8, u32) {
    let mut call = vec![46];
    let number = |call: &mut Vec<u8>, n: u32| call.extend(n.to_le_bytes());
    let bytes = |call: &mut Vec<u8>, bytes: &[u8]| {
        call.extend((bytes.len() as u32).to_le_bytes());
        call.extend(bytes);
    };
    number(&mut call, 0);
    bytes(&mut call, &sha256(text(folder)));
    number(&mut call, 5);
    for word in [row, "", title] {
        bytes(&mut call, word.as_bytes());
    }
    number(&mut call, 2);
    bytes(&mut call, key);
    bytes(&mut call, title.to_lowercase().replace(' ', "-").as_bytes());
    bytes(&mut call, b"");
    let mut client = here.frame(&call);
    client.0.set_read_timeout(Some(std::time::Duration::from_secs(60))).unwrap();
    let reply = client.read();
    (reply[0], u32::from_le_bytes(reply[1..5].try_into().unwrap()))
}

fn bytes_of(hex: &str) -> Vec<u8> {
    (0..32).map(|n| u8::from_str_radix(&hex[n * 2..n * 2 + 2], 16).unwrap()).collect()
}

fn sha256(text: &str) -> Vec<u8> {
    let tool = if cfg!(target_os = "macos") { ("/usr/bin/shasum", vec!["-a", "256"]) } else { ("/usr/bin/sha256sum", vec![]) };
    let mut child = Command::new(tool.0).args(tool.1).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), text.as_bytes()).unwrap();
    bytes_of(&String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap())
}

/// The starting point a repository's entry of `projects bases` tells under
/// `which`: its key.
#[track_caller]
fn starts<'a>(bases: &'a str, id: &str, which: &str) -> &'a str {
    let (_, repositories) = bases.split_once(r#""repositories":["#).unwrap_or_else(|| panic!("{bases}"));
    let (_, one) = repositories.split_once(&format!(r#"{{"id":"{id}""#)).unwrap_or_else(|| panic!("no {id} in {bases}"));
    field(one.split_once(&format!(r#""{which}":{{"#)).unwrap().1, "key")
}

/// Whether the repository is ticked for the next new branch.
fn ticked(host: &Host, row: &str, id: &str) -> bool {
    let bases = host.ok(&["projects", "bases", row]);
    let (_, repositories) = bases.split_once(r#""repositories":["#).unwrap();
    repositories.split_once(&format!(r#"{{"id":"{id}""#)).unwrap().1.split_once(r#""ticked":"#).unwrap().1.starts_with("true")
}

#[test]
fn the_next_new_branch_is_made_in_the_ones_the_last_was() {
    let two = Two::new();
    assert!(ticked(&two.host, &two.row, &two.other));
    // In the project's own alone, still in a folder that has room for the
    // other.
    let answer = two.create("Only web", &["--repositories", &two.row]);
    let place = two.place("only-web");
    stands(&place.join("web"), &two.web, "ms/only-web", "main");
    assert!(!place.join("server").exists() && !answer.contains(r#""name":"server""#), "{answer}");
    assert!(!ticked(&two.host, &two.row, &two.other));
    two.create("Again", &[]);
    assert!(two.place("again").join("web").exists() && !two.place("again").join("server").exists());
    // The project's own always takes part, whoever is named.
    two.create("Both", &["--repositories", &two.other]);
    assert!(two.place("both").join("web").exists() && two.place("both").join("server").exists());
    assert!(ticked(&two.host, &two.row, &two.other));
    // From a piece of work it is made in those that one has.
    let (only, both) = (two.work("only-web"), two.work("both"));
    two.host.ok(&["projects", "create", &only, "From web"]);
    assert!(two.place("from-web").join("web").exists() && !two.place("from-web").join("server").exists());
    two.host.ok(&["projects", "create", &both, "From both"]);
    assert!(two.place("from-both").join("server").exists());
    assert!(ticked(&two.host, &two.row, &two.other), "nobody said in which");
    assert_eq!(two.refused("Other", &["--repositories", &"ab".repeat(16)]), "This repository is not in the project any more. Refresh Projects.");
}

#[test]
fn each_repository_starts_where_it_is_said_to() {
    let two = Two::new();
    let release = head(&two.server);
    git(&two.server, &["branch", "release"]);
    git(&two.server, &["commit", "--quiet", "--allow-empty", "-m", "Later"]);
    // Its own list has every branch of it.
    let all = two.host.ok(&["projects", "bases", &two.other]);
    let (before, _) = all.split_once(r#","name":"release""#).unwrap();
    let key = field(&before[before.rfind('{').unwrap()..], "key").to_owned();
    let answer = two.create("Fix login", &["--from", &two.other, &key]);
    let place = two.place("fix-login");
    let (web, server) = (place.join("web"), place.join("server"));
    stands(&web, &two.web, "ms/fix-login", "main");
    assert_eq!(head(&server), release);
    assert_eq!(says(&two.server, &["config", "--local", "--get", "branch.ms/fix-login.moonshipBase"]), "release");
    assert!(answer.contains(&format!(r#""name":"server","head":"{release}""#)), "{answer}");

    // On from there: each from the branch of the piece of work, whether a
    // window says so for each or one of before for the first alone.
    let work = two.work("fix-login");
    for folder in [&web, &server] {
        git(folder, &["commit", "--quiet", "--allow-empty", "-m", "Work"]);
    }
    let bases = two.host.ok(&["projects", "bases", &work]);
    let other = field(row(&two.host.ok(&["projects", "list"]), &web).split_once("},{").unwrap().1, "id").to_owned();
    assert_eq!(field(&bases, "key"), starts(&bases, &two.row, "here"));
    let (first, second) = (starts(&bases, &two.row, "here"), starts(&bases, &two.other, "here"));
    two.host.ok(&["projects", "create", &work, "On top", "--base", first, "--from", &other, second]);
    two.host.ok(&["projects", "create", &work, "On top too", "--base", first]);
    for label in ["on-top", "on-top-too"] {
        for (name, from, source) in [("web", &web, &two.web), ("server", &server, &two.server)] {
            assert_eq!(head(&two.place(label).join(name)), head(from), "{name} of {label}");
            assert_eq!(says(source, &["config", "--local", "--get", &format!("branch.ms/{label}.moonshipBase")]), "ms/fix-login");
        }
    }
    // At a commit of the first, as a conversation goes on from one of its
    // turns: the others from where they are in that work, and all of them to
    // go back to their usual branch.
    let earlier = says(&web, &["rev-parse", "HEAD~1"]);
    two.host.ok(&["projects", "create", &work, "A turn", "--commit", &earlier]);
    let turn = two.place("a-turn");
    assert_eq!((head(&turn.join("web")), head(&turn.join("server"))), (earlier, head(&server)));
    two.create("At a commit", &["--from", &two.other, &release]);
    assert_eq!((head(&two.place("at-a-commit").join("web")), head(&two.place("at-a-commit").join("server"))), (head(&two.web), release));
    for (source, label, base) in [(&two.web, "a-turn", "main"), (&two.web, "at-a-commit", "main"), (&two.server, "at-a-commit", "develop")] {
        assert_eq!(says(source, &["config", "--local", "--get", &format!("branch.ms/{label}.moonshipBase")]), base);
    }
    assert_eq!(two.refused("No such", &["--from", &two.other, "abcdef0123"]), "server: No commit abcdef0123 in this repository. Fetch it first, or check the hash.");
    // One that gets no branch starts nowhere.
    let why = two.refused("Third", &["--repositories", &two.row, "--from", &two.other, &key]);
    assert_eq!(why, "server gets no branch here. Name it in --repositories too.");
}

/// Where nobody said in which repositories, as on the command line and in a
/// scheduled task's run.
#[test]
fn a_repository_that_takes_no_part_in_a_new_branch_is_named() {
    let two = Two::new();
    let away = two.server.with_file_name("elsewhere");
    fs::rename(&two.server, &away).unwrap();
    let answer = two.create("Fix login", &[]);
    assert!(answer.ends_with(r#","warning":"No branch was made in server. Its folder is not there."}"#), "{answer}");
    // One that a person names has to be able to.
    assert_eq!(two.refused("Second", &["--repositories", &two.other]), "server: Its folder is not there.");
    fs::rename(&away, &two.server).unwrap();
    let answer = two.create("Second", &[]);
    assert!(!answer.contains("warning") && two.place("second").join("server").is_dir(), "{answer}");
}

#[test]
fn one_more_repository_joins_a_work_that_is_there() {
    let two = Two::new();
    two.create("Only web", &["--repositories", &two.row]);
    let (place, work) = (two.place("only-web"), two.work("only-web"));
    let server = place.join("server");
    let join = |row: &str, more: &[&str]| [&["projects", "join", row, &two.other], more].concat().into_iter().map(str::to_owned).collect::<Vec<_>>();
    let refused = |row: &str| {
        let args = join(row, &[]);
        why_not(&two.host, &args.iter().map(String::as_str).collect::<Vec<_>>())
    };
    assert_eq!(refused(&two.row), "Only a workspace on a branch of its own takes another repository.");
    git(&two.server, &["branch", "ms/only-web"]);
    assert_eq!(refused(&work), "server has a branch ms/only-web already. Rename or delete it there first.");
    git(&two.server, &["branch", "-D", "ms/only-web"]);
    // Every agent of the work gets the folder: only a person says so.
    let said = super::repositories::in_a_terminal(&two.host, &two.web, &format!("'{}' projects join {work} {}", env!("CARGO_BIN_EXE_moonship"), two.other));
    assert!(said.contains("only a person can give a workspace another repository") || said.contains("give a workspace another repository"), "{said}");
    assert!(!server.exists());

    // Its setup runs in a tab of its own there, and nowhere else.
    fs::write(two.server.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    two.host.install("bin/pnpm", "#!/bin/sh\npwd -P >> \"$HOME/setup-ran\"\n");
    two.host.ok(&["projects", "setup", text(&two.server), "--on"]);
    let answer = two.host.ok(&["projects", "join", &work, &two.other]);
    stands(&server, &two.server, "ms/only-web", "develop");
    let list = two.host.ok(&["projects", "list"]);
    let made = row(&list, &place.join("web"));
    let id = field(made.split_once("},{").unwrap().1, "id");
    assert_eq!(
        answer,
        format!(
            r#"{{"version":1,"id":"{id}","name":"server","folder":"{}","branch":"ms/only-web","head":"{}","baseStatus":"local","terminal":3}}"#,
            server.display(), head(&two.server),
        )
    );
    assert!(made.contains(r#""terminals":[1,3]"#), "{made}");
    until(|| fs::read_to_string(two.host.0.join("setup-ran")).is_ok_and(|ran| ran.trim_end() == text(&server)));
    assert_eq!(refused(&work), "server is in this workspace already.");
}

/// The power went in the middle of a joining, or the window that did it was
/// quit: Git has the worktree, and the Core was not told of it.
#[test]
fn a_joining_that_was_cut_off_goes_on_from_what_it_left() {
    let two = Two::new();
    two.create("Only web", &["--repositories", &two.row]);
    let (place, work) = (two.place("only-web"), two.work("only-web"));
    let (server, first) = (place.join("server"), head(&two.server));
    let join = ["projects", "join", &work, &two.other];
    let there = "server has a branch ms/only-web already. Rename or delete it there first.";
    let kept = |key: &str| says(&two.server, &["config", "--local", "--get", &format!("branch.ms/only-web.{key}")]);
    git(&two.server, &["worktree", "add", "--quiet", "--no-track", "-b", "ms/only-web", "--", text(&server), &first]);
    // Without Moonship's note it may be a person's own.
    assert_eq!(why_not(&two.host, &join), there);
    // As Git leaves one it was cut off in: locked by itself, and a file not
    // written yet. Within a moment it may still be at it.
    let lock = private(&server).join("locked");
    fs::write(&lock, "initializing").unwrap();
    fs::remove_file(server.join("notes")).unwrap();
    assert_eq!(why_not(&two.host, &join), there);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    fs::File::open(&lock).unwrap().set_modified(old).unwrap();
    git(&two.server, &["commit", "--quiet", "--allow-empty", "-m", "Later"]);
    let answer = two.host.ok(&join);
    assert!(answer.contains(&format!(r#""folder":"{}","branch":"ms/only-web","head":"{first}""#, server.display())), "{answer}");
    assert!(server.join("notes").exists() && !lock.exists());
    assert_eq!((kept("moonshipBase").as_str(), kept("moonshipStart"), kept("moonshipFolder").as_str()), ("develop", first, text(&server)));
    // It goes with the others, as any that joined.
    let seen = two.host.ok(&["projects", "delete", &work]);
    two.host.ok(&["projects", "delete", &work, field(&seen, "key")]);
    assert!(!place.exists());
    assert_eq!(says(&two.server, &["branch", "--format=%(refname:short)"]), "develop");
}

/// A second press, or another window, while the first is still at it.
#[test]
fn a_repository_that_joins_twice_at_once_joins_once() {
    let two = Two::new();
    two.create("Only web", &["--repositories", &two.row]);
    let (place, work) = (two.place("only-web"), two.work("only-web"));
    // What is ignored and needed is copied after Git made it.
    fs::write(two.server.join(".env"), "KEY=1\n").unwrap();
    let said: Vec<_> = std::thread::scope(|scope| {
        let both: Vec<_> = (0..2).map(|_| scope.spawn(|| two.host.run(&["projects", "join", &work, &two.other]))).collect();
        both.into_iter().map(|one| one.join().unwrap()).collect()
    });
    let (done, refused): (Vec<_>, Vec<_>) = said.iter().partition(|out| out.status.success());
    assert_eq!((done.len(), refused.len()), (1, 1), "{said:?}");
    assert!(String::from_utf8_lossy(&refused[0].stderr).contains("server is in this workspace already."), "{refused:?}");
    stands(&place.join("server"), &two.server, "ms/only-web", "develop");
    assert_eq!(fs::read_to_string(place.join("server/.env")).unwrap(), "KEY=1\n");
}

/// One that Moonship had noted before it ended is taken as it is, with what
/// was written there since; and where the Core refuses it, it stays.
#[test]
fn what_a_joining_left_is_never_taken_back() {
    let two = Two::new();
    two.create("Only web", &["--repositories", &two.row]);
    let (place, work) = (two.place("only-web"), two.work("only-web"));
    let server = place.join("server");
    let join = ["projects", "join", &work, &two.other];
    git(&two.server, &["worktree", "add", "--quiet", "--no-track", "-b", "ms/only-web", "--", text(&server), "HEAD"]);
    git(&two.server, &["config", "--local", "branch.ms/only-web.moonshipFolder", text(&server)]);
    fs::write(server.join("draft"), "half\n").unwrap();
    // Somebody has it as a workspace of its own.
    let own = add(&two.host, &server);
    assert_eq!(why_not(&two.host, &join), "Moonship could not check the new folders.");
    assert_eq!(fs::read_to_string(server.join("draft")).unwrap(), "half\n");
    two.host.ok(&["projects", "forget", &own]);
    let answer = two.host.ok(&join);
    assert!(answer.contains(&format!(r#""folder":"{}""#, server.display())), "{answer}");
    assert_eq!(fs::read_to_string(server.join("draft")).unwrap(), "half\n");
    assert_eq!(why_not(&two.host, &join), "server is in this workspace already.");
}

/// The folder of an added repository was moved: added from where it is now it
/// is the one it was, and the works that have it go on with it.
#[test]
fn an_added_repository_that_moved_is_the_one_it_was() {
    let two = Two::new();
    for name in ["Fix login", "Second"] {
        two.create(name, &[]);
    }
    let (first, second) = (two.place("fix-login"), two.place("second"));
    let work = two.work("fix-login");
    fs::write(first.join("server/draft.txt"), "mine\n").unwrap();
    let moved = two.server.with_file_name("srv");
    fs::rename(&two.server, &moved).unwrap();
    // Its worktrees look for it where nothing is.
    let why = format!("server is not at {} any more. Add it to the project from where it is now first.", two.server.display());
    assert_eq!(why_not(&two.host, &["projects", "delete", &work]), why);
    let answer = two.host.ok(&["projects", "repositories", text(&two.web), "add", text(&moved)]);
    assert_eq!((field(&answer, "added"), ways(&answer)), (two.other.as_str(), vec![".".to_owned(), "../srv".to_owned()]), "{answer}");
    assert_eq!(says(&first.join("server"), &["status", "--porcelain"]), "?? draft.txt");
    assert_eq!(says(&second.join("server"), &["status", "--porcelain"]), "");
    // Adding it once more says that it is there.
    assert_eq!(why_not(&two.host, &["projects", "repositories", text(&two.web), "add", text(&moved)]), "srv is in this project already.");
    // New work has a branch in it, and one from before is deleted with its own.
    two.create("Third", &[]);
    assert_eq!(branch(&two.place("third").join("srv")), "ms/third");
    let seen = two.host.ok(&["projects", "delete", &work]);
    assert!(seen.contains(r#""name":"srv""#) && seen.contains(r#""uncommitted":1,"branch":"ms/fix-login""#), "{seen}");
    two.host.ok(&["projects", "delete", &work, field(&seen, "key")]);
    assert!(!first.exists());
    assert_eq!(says(&moved, &["branch", "--format=%(refname:short)"]), "develop\nms/second\nms/third");
}

/// The same where a person took the lost one out before.
#[test]
fn one_that_moved_and_was_taken_out_comes_back_as_the_one_it_was() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let moved = two.server.with_file_name("srv");
    fs::rename(&two.server, &moved).unwrap();
    two.host.ok(&["projects", "repositories", text(&two.web), "remove", &two.other]);
    let answer = two.host.ok(&["projects", "repositories", text(&two.web), "add", text(&moved)]);
    assert_eq!((field(&answer, "added"), ways(&answer)), (two.other.as_str(), vec![".".to_owned(), "../srv".to_owned()]), "{answer}");
    assert_eq!(says(&two.place("fix-login").join("server"), &["status", "--porcelain"]), "");
    // Another clone of it is another repository, and no worktree goes to it.
    let clone = two.server.with_file_name("clone");
    git(&moved, &["clone", "--quiet", ".", text(&clone)]);
    assert_ne!(join_in(&two.host, &two.web, &clone), two.other);
    assert_eq!(branch(&two.place("fix-login").join("server")), "ms/fix-login");
}

/// Some keep a repository bare, and work in its worktrees alone.
#[test]
fn a_repository_that_is_a_worktree_of_a_bare_one_takes_part() {
    let host = Host::new();
    let (web, source) = (filled(&host, "code/web", "main"), filled(&host, "code/source", "main"));
    let (bare, server) = (host.0.join("code/server.git"), host.0.join("code/server"));
    git(&source, &["clone", "--quiet", "--bare", ".", text(&bare)]);
    git(&bare, &["worktree", "add", "--quiet", text(&server), "main"]);
    let row = add(&host, &web);
    let other = join_in(&host, &web, &server);
    host.ok(&["projects", "create", &row, "Fix login"]);
    let made = place(&host, &row, "fix-login");
    assert_eq!((branch(&made.join("web")), branch(&made.join("server"))), ("ms/fix-login".into(), "ms/fix-login".into()));
    // It joins one that is there, and goes with it.
    host.ok(&["projects", "create", &row, "Only web", "--repositories", &row]);
    let made = place(&host, &row, "only-web");
    let work = id_of(&host.ok(&["projects", "list"]), &made.join("web"));
    host.ok(&["projects", "join", &work, &other]);
    assert_eq!(branch(&made.join("server")), "ms/only-web");
    let seen = host.ok(&["projects", "delete", &work]);
    host.ok(&["projects", "delete", &work, field(&seen, "key")]);
    assert!(!made.exists());
    assert_eq!(says(&bare, &["branch", "--format=%(refname:short)"]), "main\nms/fix-login");
}

/// So does the project whose own folder is such a worktree: a new branch of it
/// stands under it in the list, and goes as any other.
#[test]
fn a_new_branch_of_a_project_whose_repository_is_kept_bare_is_of_that_project() {
    let host = Host::new();
    let source = filled(&host, "code/source", "main");
    let (bare, main) = (host.0.join("code/orbit.git"), host.0.join("code/orbit"));
    git(&source, &["clone", "--quiet", "--bare", ".", text(&bare)]);
    git(&bare, &["worktree", "add", "--quiet", text(&main), "main"]);
    let project = add(&host, &main);
    let made = |name: &str, from: &str| {
        let before = host.ok(&["projects", "list"]);
        host.ok(&["projects", "create", from, name]);
        let list = host.ok(&["projects", "list"]);
        let told = list.split(r#"{"id":""#).skip(1).find(|row| !before.contains(&row[..32])).unwrap_or_else(|| panic!("{list}")).to_owned();
        assert_eq!(field(&told, "root"), text(&main), "{told}");
        assert!(!told.contains(r#""repositories":["#) && !told.contains(r#""place":"/"#), "{told}");
        (told[..32].to_owned(), PathBuf::from(field(&told, "folder")))
    };
    let (first, folder) = made("Fix login", &project);
    // Also one begun from there.
    let (second, other) = made("Next", &first);
    assert_eq!((branch(&folder), branch(&other)), ("ms/fix-login".into(), "ms/next".into()));
    host.ok(&["shutdown"]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(list.matches(&format!(r#""root":"{}""#, main.display())).count(), 3, "{list}");
    fs::write(folder.join("draft.txt"), "half\n").unwrap();
    for (id, at) in [(&first, &folder), (&second, &other)] {
        let seen = host.ok(&["projects", "delete", id]);
        host.ok(&["projects", "delete", id, field(&seen, "key")]);
        assert!(!at.exists(), "{seen}");
    }
    assert_eq!(says(&bare, &["branch", "--format=%(refname:short)"]), "main");
    assert_eq!(host.ok(&["projects", "list"]).matches(r#"{"id":""#).count(), 1);
}

/// A folder of the worktrees of one repository, which is kept bare beside
/// them, holds no several: nothing in it is taken by itself, and a person adds
/// one of them.
#[test]
fn the_worktrees_of_one_repository_are_not_found_as_several() {
    let host = Host::new();
    let source = filled(&host, "code/source", "main");
    let orbit = host.0.join("code/orbit");
    let (bare, main, feature) = (orbit.join("orbit.git"), orbit.join("main"), orbit.join("feature"));
    fs::create_dir(&orbit).unwrap();
    git(&source, &["clone", "--quiet", "--bare", ".", text(&bare)]);
    git(&bare, &["worktree", "add", "--quiet", text(&main), "main"]);
    git(&bare, &["worktree", "add", "--quiet", "-b", "feature", text(&feature), "main"]);
    let row = add(&host, &orbit);
    let has = |which: &str| {
        let answer = host.ok(&["projects", "repositories", text(&orbit)]);
        answer.split_once(&format!(r#""{which}":["#)).unwrap().1.split_once(']').unwrap().0.to_owned()
    };
    assert_eq!((has("repositories"), has("found")), (String::new(), format!(r#""{}","{}""#, feature.display(), main.display())));
    join_in(&host, &orbit, &main);
    assert_eq!((ways(&host.ok(&["projects", "repositories", text(&orbit)])), has("found")), (vec!["main".to_owned()], String::new()));
    let again = ["projects", "repositories", text(&orbit), "add", text(&feature)];
    assert_eq!(why_not(&host, &again), "feature is a worktree of the same repository as main, which is in this project already.");
    host.ok(&["projects", "create", &row, "Fix login"]);
    assert_eq!(branch(&place(&host, &row, "fix-login").join("main")), "ms/fix-login");
}

/// A work of a project of one repository is a worktree by itself. What joins
/// it stands beside it, and goes with it.
#[test]
fn a_repository_joins_a_work_of_before_beside_it() {
    let host = Host::new();
    let (web, server) = (filled(&host, "code/web", "main"), filled(&host, "code/server", "develop"));
    let project = add(&host, &web);
    host.ok(&["projects", "create", &project, "Fix login"]);
    let first = place(&host, &project, "fix-login");
    stands(&first, &web, "ms/fix-login", "main");
    assert!(!host.0.join("state/restore.projects.repositories").exists(), "nothing new is kept for one");
    let other = join_in(&host, &web, &server);
    let work = id_of(&host.ok(&["projects", "list"]), &first);
    host.ok(&["projects", "join", &work, &other]);
    let second = first.with_file_name("fix-login-server");
    stands(&second, &server, "ms/fix-login", "develop");
    let made = row(&host.ok(&["projects", "list"]), &first);
    assert!(made.contains(r#""at":"../fix-login-server""#) && made.contains(r#""deletable":true"#), "{made}");
    for folder in [&first, &second] {
        fs::write(folder.join("draft"), "half\n").unwrap();
    }
    let seen = host.ok(&["projects", "delete", &work]);
    assert!(seen.contains(r#""uncommitted":2,"#) && seen.contains(r#""loose":[]"#), "{seen}");
    host.ok(&["projects", "delete", &work, field(&seen, "key")]);
    assert!(!first.exists() && !second.exists());
    assert_eq!((stashed(&web), stashed(&server)), (vec!["draft".to_owned()], vec!["draft".to_owned()]));
    until(|| fs::read_dir(first.parent().unwrap()).unwrap().next().is_none());
}

/// The Core knows what a row has in it. Where the file that says it is not
/// handed out in the very moment of a deletion, one worktree alone would go,
/// and the other be nobody's.
#[test]
fn a_work_goes_as_a_whole_also_while_what_is_kept_of_it_cannot_be_read() {
    let host = Host::new();
    let (web, server) = (filled(&host, "code/web", "main"), filled(&host, "code/server", "develop"));
    let project = add(&host, &web);
    host.ok(&["projects", "create", &project, "Fix login"]);
    let (first, other) = (place(&host, &project, "fix-login"), join_in(&host, &web, &server));
    let work = id_of(&host.ok(&["projects", "list"]), &first);
    host.ok(&["projects", "join", &work, &other]);
    let second = first.with_file_name("fix-login-server");
    fs::write(second.join("draft"), "half\n").unwrap();
    fs::set_permissions(host.0.join("state/restore.projects.repositories"), std::os::unix::fs::PermissionsExt::from_mode(0o200)).unwrap();
    let seen = host.ok(&["projects", "delete", &work]);
    assert!(seen.contains(r#""uncommitted":1,"#), "{seen}");
    host.ok(&["projects", "delete", &work, field(&seen, "key")]);
    assert!(!first.exists() && !second.exists());
    assert_eq!(stashed(&server), ["draft"]);
}

/// What a stand-in installer and a stand-in agent say of where they ran.
const PNPM: &str = "#!/bin/sh\necho \"$(pwd -P) root=$MOONSHIP_PROJECT_ROOT name=$MOONSHIP_WORKSPACE_NAME\" >> \"$HOME/setup-ran\"\n";
const AGENT: &str = "#!/bin/sh\necho \"$(pwd -P) setup=$(cat \"$HOME/setup-ran\" 2>/dev/null | wc -l | tr -d ' ')\" > \"$HOME/agent-started\"\nexec /bin/cat\n";

#[test]
fn the_setup_of_a_second_repository_runs_in_its_folder_before_the_agent_starts_in_the_first() {
    let two = Two::new();
    fs::write(two.server.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    two.host.install("bin/pnpm", PNPM);
    two.host.install("bin/codex", AGENT);
    two.host.ok(&["projects", "setup", text(&two.server), "--on"]);
    two.create("Fix login", &["--agent", "codex", "--task", "Go"]);
    until(|| two.host.0.join("agent-started").exists());
    let place = two.place("fix-login");
    let ran = fs::read_to_string(two.host.0.join("setup-ran")).unwrap();
    assert_eq!(ran.trim_end(), format!("{} root={} name=Fix login", place.join("server").display(), two.server.display()));
    let started = fs::read_to_string(two.host.0.join("agent-started")).unwrap();
    assert_eq!(started.trim_end(), format!("{} setup=1", place.join("web").display()));
}

/// What the stash of the repository at `folder` holds, by name.
fn stashed(folder: &Path) -> Vec<String> {
    if says(folder, &["stash", "list"]).is_empty() {
        return Vec::new();
    }
    let mut names: Vec<String> = says(folder, &["stash", "show", "--include-untracked", "--name-only", "--format="]).lines().map(str::to_owned).collect();
    names.sort();
    names
}

/// The Core keeps folders by which a deletion goes later. It looks at each
/// by itself: whoever speaks to it as its worker does may say anything.
#[test]
fn a_work_is_kept_only_where_its_folders_are_what_is_said_of_them() {
    const UNCHECKED: &str = "Moonship could not check the new folders.";
    let two = Two::new();
    let host = &two.host;
    let (place, link, elsewhere) = (two.place("by-hand"), two.place("a-link"), host.0.join("elsewhere"));
    let (web, server, plain) = (place.join("web"), place.join("server"), place.join("plain"));
    fs::create_dir_all(&plain).unwrap();
    std::os::unix::fs::symlink(&place, &link).unwrap();
    for (source, branch, folder) in [(&two.web, "ms/by-hand", &web), (&two.server, "ms/by-hand", &server), (&two.server, "elsewhere", &elsewhere)] {
        git(source, &["worktree", "add", "--quiet", "-b", branch, text(folder)]);
    }
    let kept = || (host.ok(&["projects", "list"]), fs::read(host.0.join("state/restore.projects.repositories")).unwrap());
    let ask = |start: &Path, place: &Path, id: &str, folder: &Path| asked(host, &["open-created-with", &two.row, text(start), text(place), "1", id, text(folder), "", "", "By hand"]);
    let before = kept();
    for (start, at, folder) in [
        // No worktree, one of another repository, one that is elsewhere, and
        // the repository itself.
        (&web, &place, &plain), (&web, &place, &web), (&web, &place, &elsewhere), (&web, &place, &two.server),
        // An agent starts in the project's own, in the folder of the work.
        (&server, &place, &server), (&plain, &place, &server), (&place, &place, &server), (&two.web, &place, &server),
        // Not where Moonship makes any, and never by way of a link.
        (&two.web, &two.web.parent().unwrap().to_path_buf(), &two.server), (&link.join("web"), &link, &link.join("server")),
    ] {
        assert_eq!(ask(start, at, &two.other, folder), Err(UNCHECKED.into()), "{} {} {}", start.display(), at.display(), folder.display());
    }
    assert_eq!(ask(&web, &place, &"ab".repeat(16), &server), Err("This repository is not in the project any more. Refresh Projects.".into()));
    assert_eq!(ask(&web, &place, &two.row, &server), Err("This repository is not in the project any more. Refresh Projects.".into()));
    assert_eq!(kept(), before);

    // As they are; and then no other work has any of it.
    let told = ask(&web, &place, &two.other, &server).unwrap();
    let work = told.split('\n').nth(1).unwrap().to_owned();
    assert!(ask(&web, &place, &two.other, &server).is_err());
    two.create("Another", &["--repositories", &two.row]);
    let another = two.work("another");
    let before = kept();
    let join = |row: &str, folder: &Path| asked(host, &["repository-join", row, &two.other, text(folder)]);
    for folder in [&server, &elsewhere, &two.server, &two.place("another"), &two.place("another").join("web")] {
        assert_eq!(join(&another, folder), Err(UNCHECKED.into()), "{}", folder.display());
    }
    assert_eq!(join(&work, &server), Err("server is in this workspace already.".into()));
    assert_eq!(join(&two.row, &elsewhere), Err("Only a workspace on a branch of its own takes another repository.".into()));
    // A worktree a person made is none that Moonship deletes with others.
    let theirs = host.0.join("theirs");
    git(&two.web, &["worktree", "add", "--quiet", "-b", "theirs", text(&theirs)]);
    let row = add(host, &theirs);
    let before_theirs = kept();
    assert_eq!(join(&row, &elsewhere), Err("Only a workspace on a branch of its own takes another repository.".into()));
    assert_eq!(kept(), before_theirs);
    assert_eq!(before.1, before_theirs.1);
}

/// The answers of this computer as any other's: `/home/dev`, and ids, keys
/// and commits counted as they come.
#[derive(Default)]
struct AnyOther(std::collections::BTreeMap<String, usize>);

impl AnyOther {
    fn says(&mut self, host: &Host, answer: &str) -> String {
        let answer = answer.replace(host.0.to_str().unwrap(), "/home/dev");
        let mut parts: Vec<String> = answer.split('"').map(str::to_owned).collect();
        for at in 0..parts.len() {
            let long = parts[at].len();
            if matches!(long, 32 | 40 | 64) && parts[at].bytes().all(|b| b.is_ascii_hexdigit()) {
                let next = self.0.keys().filter(|known| known.len() == long).count() + 1;
                parts[at] = format!("{:0long$}", self.0.entry(parts[at].clone()).or_insert(next));
            } else if at > 1 && parts[at - 2] == "short" {
                parts[at] = "0".repeat(long);
            }
        }
        let mut answer = parts.join("\"");
        // The folder of a project's works has eight digits of where that is.
        let digits = |name: &str| answer.split_once(&format!("Moonship Workspaces/{name}-")).map(|(_, rest)| format!("{name}-{}", &rest[..8]));
        for (name, whole) in ["web", "acme"].map(|name| (name, digits(name))) {
            answer = whole.map_or(answer.clone(), |whole| answer.replace(&whole, &format!("{name}-0000")));
        }
        let (before, agents) = answer.split_once(r#""agents":["#).unwrap_or((&answer, ""));
        if agents.is_empty() { answer } else { format!(r#"{before}"agents":[{}"#, &agents[agents.find(']').unwrap()..]) }
    }
}

/// The window's and the phones' tests read these answers from one file:
/// this computer gives them to the byte.
#[test]
fn work_in_several_is_told_as_the_other_tests_have_it() {
    let mut told = Vec::new();
    let (two, mut any) = (Two::new(), AnyOther::default());
    let host = &two.host;
    // Something half done is checked out in the one, the other goes its own
    // way, and a third has no commit yet.
    git(&two.web, &["switch", "--quiet", "-c", "half-done"]);
    git(&two.server, &["commit", "--quiet", "--allow-empty", "-m", "Limits"]);
    let notes = repository(host, "code/notes", "main");
    git(&notes, &["update-ref", "-d", "HEAD"]);
    let third = join_in(host, &two.web, &notes);
    let mut say = |which: &str, answer: &str| told.push(format!("\"{which}\": {}", any.says(host, answer)));
    say("bases", &host.ok(&["projects", "bases", &two.row]));
    say("created", &two.create("Fix login", &[]));
    git(&notes, &["commit", "--quiet", "--allow-empty", "-m", "First"]);
    let work = two.work("fix-login");
    say("joined", &host.ok(&["projects", "join", &work, &third]));
    let place = two.place("fix-login");
    git(&place.join("web"), &["commit", "--quiet", "--allow-empty", "-m", "Work"]);
    fs::write(place.join("server/draft"), "half\n").unwrap();
    fs::write(place.join("server/.env.local"), "KEY=1\n").unwrap();
    fs::write(place.join("notes.md"), "Ask about the limits\n").unwrap();
    let seen = host.ok(&["projects", "delete", &work]);
    say("deletion", &seen);
    say("deleted", &host.ok(&["projects", "delete", &work, field(&seen, "key")]));

    // A folder without Git, with what stands beside the two in it.
    let (host, mut any) = (Host::new(), AnyOther::default());
    let acme = host.0.join("acme");
    for name in ["api", "web"] {
        let folder = filled(&host, &format!("acme/{name}"), "main");
        git(&folder, &["commit", "--quiet", "--allow-empty", "-m", name]);
    }
    fs::create_dir(acme.join("docs")).unwrap();
    fs::write(acme.join("docs/limits.md"), "Ten a second\n").unwrap();
    fs::write(acme.join("README.md"), "Both of them\n").unwrap();
    fs::File::create(acme.join("recording.mov")).unwrap().set_len(300 << 20).unwrap();
    let row = add(&host, &acme);
    let mut say = |which: &str, answer: &str| told.push(format!("\"{which}\": {}", any.says(&host, answer)));
    say("bases in a folder", &host.ok(&["projects", "bases", &row]));
    say("created in a folder", &host.ok(&["projects", "create", &row, "Fix login"]));

    let (_, works) = include_str!("../repositories/told.json").split_once("\"works\": {\n").unwrap_or_default();
    let told = told.join(",\n");
    assert!(told == works.split_once("\n  }").unwrap_or_default().0, "this computer tells it so:\n{told}\n");
}

#[test]
fn what_is_lost_is_told_by_repository() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let (place, row) = (two.place("fix-login"), two.work("fix-login"));
    let (web, server) = (place.join("web"), place.join("server"));
    // Ignored files in both, one made beside them, and in server a commit
    // that is nowhere else and three files that are in none.
    fs::write(web.join("notes.db"), "rows\n").unwrap();
    fs::write(server.join(".env.local"), "KEY=1\n").unwrap();
    fs::write(place.join("notes.md"), "mine\n").unwrap();
    fs::write(server.join("idea"), "one\n").unwrap();
    git(&server, &["add", "idea"]);
    git(&server, &["commit", "--quiet", "-m", "Idea"]);
    for name in ["a", "b", "c"] {
        fs::write(server.join(name), "draft\n").unwrap();
    }
    let list = two.host.ok(&["projects", "list"]);
    let other = field(self::row(&list, &web).split_once(r#"},{"#).unwrap().1, "id").to_owned();
    let seen = two.host.ok(&["projects", "delete", &row]);
    assert_eq!(
        seen.replace(field(&seen, "key"), "KEY"),
        format!(
            concat!(
                r#"{{"version":1,"key":"KEY","workspace":"{0}","name":"Fix login","folder":"deleted","terminals":[1],"#,
                r#""uncommitted":3,"branch":"ms/fix-login","commits":1,"lost":["web/notes.db","server/.env.local","notes.md"],"more":0,"#,
                r#""repositories":[{{"id":"{0}","name":"web","folder":"{2}","uncommitted":0,"branch":"ms/fix-login","commits":0,"lost":["notes.db"],"more":0}},"#,
                r#"{{"id":"{1}","name":"server","folder":"{3}","uncommitted":3,"branch":"ms/fix-login","commits":1,"lost":[".env.local"],"more":0}}],"#,
                r#""loose":["notes.md"]}}"#
            ),
            row, other, web.display(), server.display(),
        )
    );
    // What came since is looked at again: here, one more beside them.
    fs::write(place.join("later.md"), "mine\n").unwrap();
    assert_eq!(why_not(&two.host, &["projects", "delete", &row, field(&seen, "key")]), "This workspace changed. Look again at what would be deleted.");
    fs::remove_file(place.join("later.md")).unwrap();

    let answer = two.host.ok(&["projects", "delete", &row, field(&seen, "key")]);
    assert_eq!(
        answer,
        format!(
            concat!(
                r#"{{"version":1,"deleted":true,"stash":"Moonship workspace \"Fix login\"","branch":"ms/fix-login","#,
                r#""repositories":[{{"id":"{}","name":"web","stash":"","branch":""}},"#,
                r#"{{"id":"{}","name":"server","stash":"Moonship workspace \"Fix login\"","branch":"ms/fix-login"}}]}}"#
            ),
            row, other,
        )
    );
    // Each kept in its own repository, and nothing else is left.
    assert_eq!((stashed(&two.web), stashed(&two.server)), (vec![], vec!["a".to_owned(), "b".into(), "c".into()]));
    assert_eq!(says(&two.server, &["log", "-1", "--format=%s", "ms/fix-login"]), "Idea");
    until(|| fs::read_dir(place.parent().unwrap()).unwrap().next().is_none());
    git(&two.server, &["branch", "-D", "ms/fix-login"]);
    two.nothing_made(&[]);
}

#[test]
fn a_deletion_plans_all_before_it_removes_one() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let (place, row) = (two.place("fix-login"), two.work("fix-login"));
    let (web, server) = (place.join("web"), place.join("server"));
    fs::write(web.join("draft"), "half\n").unwrap();
    let refused = |why: &str| {
        assert_eq!(why_not(&two.host, &["projects", "delete", &row]), why);
        assert_eq!(fs::read_to_string(web.join("draft")).unwrap(), "half\n");
        assert!(server.join("notes").exists() && stashed(&two.web).is_empty());
    };
    let merge = private(&server).join("MERGE_HEAD");
    fs::write(&merge, format!("{}\n", head(&server))).unwrap();
    refused("server: Finish or abort the merge or rebase in this workspace first.");
    fs::remove_file(merge).unwrap();
    // A repository that somebody made beside them is theirs.
    let lib = place.join("tools/lib");
    fs::create_dir_all(&lib).unwrap();
    git(&lib, &["init", "--quiet"]);
    refused("There is another Git repository in tools/lib. Move it out first.");
    fs::remove_dir_all(place.join("tools")).unwrap();
    // Nor does it go while another row uses one of its folders.
    two.host.ok(&["projects", "share", &row, "Reading"]);
    refused("“Reading” uses this folder too. Delete it first.");
}

/// A folder of a name that tools use holds somebody's work all the same.
#[test]
fn a_repository_cloned_beside_the_worktrees_never_goes_with_them_unsaid() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let (place, row) = (two.place("fix-login"), two.work("fix-login"));
    let look = || two.host.ok(&["projects", "delete", &row]);
    // One that a tool fetched has nothing that is not where it came from.
    let fetched = place.join(".build/checkouts/server");
    fs::create_dir_all(fetched.parent().unwrap()).unwrap();
    git(&two.server, &["clone", "--quiet", ".", text(&fetched)]);
    git(&fetched, &["checkout", "--quiet", "--detach"]);
    let seen = look();
    assert!(seen.contains(r#""loose":[]"#), "{seen}");
    // One in which somebody worked meanwhile, and another.
    git(&fetched, &["commit", "--quiet", "--allow-empty", "-m", "An hour of work"]);
    let refused = |at: &str| {
        let why = format!("There is another Git repository in {at}. Move it out first.");
        assert_eq!(why_not(&two.host, &["projects", "delete", &row]), why);
        assert_eq!(why_not(&two.host, &["projects", "delete", &row, field(&seen, "key")]), why);
        let clean = two.host.ok(&["projects", "cleanup", text(&two.web)]);
        assert!(!clean.contains(r#""safe":true"#), "{clean}");
    };
    refused(".build/checkouts/server");
    fs::remove_dir_all(place.join(".build")).unwrap();
    let lib = place.join("vendor/lib");
    fs::create_dir_all(&lib).unwrap();
    git(&lib, &["init", "--quiet", "-b", "main"]);
    git(&lib, &["commit", "--quiet", "--allow-empty", "-m", "Days of work"]);
    refused("vendor/lib");
    fs::remove_dir_all(place.join("vendor")).unwrap();
    two.host.ok(&["projects", "delete", &row, field(&look(), "key")]);
    assert!(!place.exists());
}

#[test]
fn a_changed_copy_is_named_also_where_the_first_worktree_is_gone() {
    let host = Host::new();
    let (api, _) = (filled(&host, "code/acme/api", "main"), filled(&host, "code/acme/web", "main"));
    let acme = host.0.join("code/acme");
    fs::write(acme.join("README.md"), "Both of them\n").unwrap();
    let project = add(&host, &acme);
    let told = row(&host.ok(&["projects", "list"]), &acme);
    let ids: Vec<&str> = told.split_once(r#""repositories":["#).unwrap().1.split("},{").map(|one| field(one, "id")).collect();
    host.ok(&["projects", "create", &project, "Fix login", "--repositories", ids[0]]);
    let place = place(&host, &project, "fix-login");
    let work = id_of(&host.ok(&["projects", "list"]), &place);
    let looked = || host.ok(&["projects", "delete", &work]);
    fs::write(place.join("README.md"), "An hour of a person's words\n").unwrap();
    assert!(looked().contains(r#""loose":["README.md"]"#), "{}", looked());
    std::thread::sleep(std::time::Duration::from_millis(50));
    host.ok(&["projects", "join", &work, ids[1]]);
    assert!(looked().contains(r#""loose":["README.md"]"#), "{}", looked());
    // Its person puts the first one away by hand.
    git(&api, &["worktree", "remove", "--force", text(&place.join("api"))]);
    assert!(looked().contains(r#""loose":["README.md"]"#), "{}", looked());
}

#[test]
fn what_was_written_beside_the_worktrees_is_named_whatever_its_folder_is_called() {
    let host = Host::new();
    let acme = host.0.join("code/acme");
    for name in ["api", "web"] {
        filled(&host, &format!("code/acme/{name}"), "main");
    }
    fs::create_dir(acme.join("build")).unwrap();
    fs::write(acme.join("build/deploy.sh"), "#!/bin/sh\necho first\n").unwrap();
    let project = add(&host, &acme);
    host.ok(&["projects", "create", &project, "Fix login"]);
    let place = place(&host, &project, "fix-login");
    let work = id_of(&host.ok(&["projects", "list"]), &place);
    let loose = || {
        let seen = host.ok(&["projects", "delete", &work]);
        seen.split_once(r#""loose":["#).unwrap().1.split_once(']').unwrap().0.to_owned()
    };
    assert_eq!(loose(), "", "as it came along");
    fs::write(place.join("build/deploy.sh"), "#!/bin/sh\necho an hour of work\n").unwrap();
    fs::create_dir(place.join("out")).unwrap();
    fs::write(place.join("out/report.md"), "What the person asked for\n").unwrap();
    fs::create_dir(place.join("node_modules")).unwrap();
    fs::write(place.join("node_modules/fetched.js"), "again\n").unwrap();
    assert_eq!(loose(), r#""build/deploy.sh","out/""#);
    let clean = host.ok(&["projects", "cleanup", text(&acme)]);
    assert!(!clean.contains(r#""safe":true"#), "{clean}");
}

#[test]
fn a_deletion_that_stops_halfway_keeps_its_row() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let (place, row) = (two.place("fix-login"), two.work("fix-login"));
    let (web, server) = (place.join("web"), place.join("server"));
    for folder in [&web, &server] {
        fs::write(folder.join("draft"), "half\n").unwrap();
    }
    // Another Git holds the project's own, which goes last: the first one is
    // in its place again, with what it had.
    let lock = private(&web).join("index.lock");
    fs::write(&lock, "").unwrap();
    let seen = two.host.ok(&["projects", "delete", &row]);
    let why = why_not(&two.host, &["projects", "delete", &row, field(&seen, "key")]);
    assert!(why.starts_with("web: Git couldn’t put the uncommitted files in its stash."), "{why}");
    let whole = || {
        for folder in [&web, &server] {
            assert_eq!(fs::read_to_string(folder.join("draft")).unwrap(), "half\n", "{}", folder.display());
            assert_eq!(branch(folder), "ms/fix-login");
        }
        let beside: Vec<_> = fs::read_dir(place.parent().unwrap()).unwrap().flatten().map(|entry| entry.file_name()).collect();
        assert_eq!(beside, ["fix-login"]);
        assert!(two.host.ok(&["projects", "list"]).contains(&row));
    };
    whole();
    fs::remove_file(&lock).unwrap();

    // One that a killed Moonship had set aside is back at the next look.
    let sign: String = sha256("server")[..4].iter().map(|b| format!("{b:02x}")).collect();
    let aside = place.with_file_name(format!(".deleting-fix-login.{sign}.{}", "ab".repeat(16)));
    git(&two.server, &["worktree", "move", text(&server), text(&aside)]);
    // Beside another of its kind a person has to look, and is told where.
    let other = place.with_file_name(format!(".deleting-fix-login.{sign}.{}", "cd".repeat(16)));
    fs::create_dir(&other).unwrap();
    assert_eq!(why_not(&two.host, &["projects", "delete", &row]), "server: An interrupted deletion needs attention. Check this worktree and Git’s stash in a Terminal.");
    fs::remove_dir(&other).unwrap();
    two.host.ok(&["projects", "delete", &row]);
    whole();

    // One that is gone, as a person removed it, holds up nothing.
    git(&two.server, &["worktree", "remove", "--force", text(&server)]);
    let seen = two.host.ok(&["projects", "delete", &row]);
    assert!(seen.contains(r#""uncommitted":1"#) && !seen.contains(r#""name":"server""#), "{seen}");
    two.host.ok(&["projects", "delete", &row, field(&seen, "key")]);
    assert!(!place.exists());
    assert!(!two.host.ok(&["projects", "list"]).contains(&row));
}

/// Also one that a person opens there from another program.
#[test]
fn a_terminal_that_opens_anywhere_in_a_work_is_in_its_one_row() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let (place, row) = (two.place("fix-login"), two.work("fix-login"));
    fs::create_dir(place.join("notes")).unwrap();
    fs::create_dir(place.join("server/src")).unwrap();
    let opens = |folder: &Path| {
        let out = two.host.command(&["open", "--", "cat"]).current_dir(folder).output().unwrap();
        assert!(out.status.success(), "{}: {}", folder.display(), String::from_utf8_lossy(&out.stderr));
    };
    for folder in ["server", "server/src", "web", "notes", ""] {
        opens(&place.join(folder));
    }
    two.host.ok(&["projects", "add", text(&place.join("server"))]);
    let rows = || two.host.ok(&["projects", "list"]).matches(r#""stage":"#).count();
    assert_eq!(rows(), 2);
    let made = self::row(&two.host.ok(&["projects", "list"]), &place.join("web")).to_owned();
    assert!(made.contains(r#""terminals":[1,2,3,4,5,6]"#), "{made}");
    let seen = two.host.ok(&["projects", "delete", &row]);
    assert!(seen.contains(r#""terminals":[1,2,3,4,5,6]"#), "{seen}");
    // A checkout there that is none of its repositories is by itself.
    let other = place.join("other");
    git(&two.server, &["worktree", "add", "--quiet", text(&other)]);
    opens(&other);
    assert_eq!(rows(), 3);
    assert!(self::row(&two.host.ok(&["projects", "list"]), &other).contains(r#""terminals":[7]"#));
}

/// A shell in the folder as it is, in the second repository of a work, which
/// a person keeps: a workspace beside the work's row that shares its folder,
/// as in a work of one repository. It is that also after an update.
#[test]
fn a_temp_project_that_is_kept_in_a_work_is_a_workspace_beside_its_row() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let (place, row) = (two.place("fix-login"), two.work("fix-login"));
    let made = two.host.command(&["projects", "temp"]).current_dir(place.join("server")).output().unwrap();
    let id = field(std::str::from_utf8(&made.stdout).unwrap(), "id").to_owned();
    let list = two.host.ok(&["projects", "list"]);
    assert!(list.contains(&format!(r#""keepIn":"{row}""#)), "{list}");
    two.host.ok(&["projects", "keep", &id]);
    let kept = || {
        let row = rows(&two.host.ok(&["projects", "list"])).into_iter().find(|row| row.starts_with(&format!(r#"{{"id":"{id}""#)));
        row.map(|row| ["root", "folder", "name"].map(|key| field(&row, key).to_owned()))
    };
    let as_it_is = kept();
    assert_eq!(as_it_is, Some([text(&two.web), text(&place.join("web")), "server"].map(str::to_owned)));
    two.host.ok(&["handoff"]);
    assert_eq!(kept(), as_it_is);
    // Its deletion takes no folder, and the work goes after it.
    assert_eq!(why_not(&two.host, &["projects", "delete", &row]), "“server” uses this folder too. Delete it first.");
    for row in [&id, &row] {
        let seen = two.host.ok(&["projects", "delete", row]);
        assert!(place.join("server").is_dir());
        two.host.ok(&["projects", "delete", row, field(&seen, "key")]);
    }
    two.nothing_made(&[]);
}

/// A version that knows no work over several repositories makes a row for a
/// Terminal in its second one, and keeps what it does not read.
#[test]
fn a_row_that_an_earlier_version_made_in_a_work_is_that_work_again() {
    let host = Host::new();
    let (web, server) = (filled(&host, "code/web", "main"), filled(&host, "code/server", "main"));
    let place = host.0.join("work");
    let (first, second) = (place.join("web"), place.join("server"));
    git(&web, &["worktree", "add", "--quiet", text(&first)]);
    git(&server, &["worktree", "add", "--quiet", text(&second)]);
    add(&host, &web);
    let rows = [&first, &second].map(|folder| add(&host, folder));
    rows.iter().for_each(|row| drop(host.ok(&["projects", "open", row])));
    let work = Frame::new(1).n(0).n(1).s(&rows[0]).s(text(&web)).s(text(&place)).n(1).s(&"ab".repeat(16)).s(text(&second)).s(text(&server));
    removed::private(&host.0.join("state/restore.projects.repositories"), &work.file());
    for _ in 0..2 {
        host.ok(&["handoff"]);
        let list = host.ok(&["projects", "list"]);
        assert!(!list.contains(&rows[1]) && list.matches(r#""stage":"#).count() == 2, "{list}");
        assert!(row(&list, &first).contains(r#""terminals":[1,2]"#), "{list}");
    }
}

/// One that ends after it set all aside and before the first is deleted
/// leaves a work whose folders are away, as one worktree's is.
#[test]
fn what_a_deletion_that_was_cut_off_set_aside_comes_back_or_is_named() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let (place, row) = (two.place("fix-login"), two.work("fix-login"));
    let (web, server) = (place.join("web"), place.join("server"));
    for folder in [&web, &server] {
        fs::write(folder.join("draft"), "half\n").unwrap();
    }
    let beside = || {
        let mut names: Vec<String> = fs::read_dir(place.parent().unwrap()).unwrap().flatten().map(|entry| entry.file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    let sign: String = sha256("server")[..4].iter().map(|b| format!("{b:02x}")).collect();
    two.cut_off(&row, &two.server, || beside().contains(&".deleting-fix-login.kept".to_owned()));
    assert_eq!((web.exists(), server.exists(), beside().len()), (false, false, 4), "{:?}", beside());
    assert!(self::row(&two.host.ok(&["projects", "list"]), &web).contains(r#""missing":true"#));
    two.host.fails(&["projects", "open", &row]);

    // An agent that was told of it wrote there meanwhile: neither goes into
    // the other.
    let name = beside().into_iter().find(|name| name.starts_with(&format!(".deleting-fix-login.{sign}."))).unwrap();
    let aside = place.with_file_name(name);
    fs::create_dir_all(&server).unwrap();
    fs::write(server.join("report.md"), "Found it\n").unwrap();
    for _ in 0..2 {
        let why = format!("server: A deletion that was cut off left its files at {}. There are others at {} by now: move those away first.", aside.display(), server.display());
        assert_eq!(why_not(&two.host, &["projects", "delete", &row]), why);
        assert_eq!(fs::read_dir(&server).unwrap().count(), 1);
        assert!(aside.join(".git").is_file());
    }
    fs::remove_file(server.join("report.md")).unwrap();
    // The Finder looked at it.
    fs::write(server.join(".DS_Store"), "its own").unwrap();
    let seen = two.host.ok(&["projects", "delete", &row]);
    assert!(seen.contains(r#""uncommitted":2"#) && seen.contains(r#""loose":[]"#), "{seen}");
    for folder in [&web, &server] {
        assert_eq!(fs::read_to_string(folder.join("draft")).unwrap(), "half\n");
    }
    assert_eq!(beside(), ["fix-login"]);
    two.host.ok(&["projects", "delete", &row, field(&seen, "key")]);
    until(|| beside().is_empty());
}

#[test]
fn what_a_deletion_kept_before_it_was_cut_off_is_told_by_the_next() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let (place, row) = (two.place("fix-login"), two.work("fix-login"));
    let (web, server) = (place.join("web"), place.join("server"));
    git(&server, &["commit", "--quiet", "--allow-empty", "-m", "An hour of work"]);
    for folder in [&web, &server] {
        fs::write(folder.join("draft"), "half\n").unwrap();
    }
    // Git's own list lacks it for a moment already as its folder gets another
    // name: what Git keeps of it is written anew for that.
    two.cut_off(&row, &two.web, || fs::read_dir(two.server.join(".git/worktrees")).map_or(true, |mut all| all.next().is_none()));
    let seen = two.host.ok(&["projects", "delete", &row]);
    assert!(seen.contains(r#""uncommitted":1"#) && !seen.contains(r#""name":"server""#), "{seen}");
    assert_eq!(fs::read_to_string(web.join("draft")).unwrap(), "half\n");
    let gone = two.host.ok(&["projects", "delete", &row, field(&seen, "key")]);
    let (whole, parts) = gone.split_once(r#""repositories":["#).unwrap();
    let kept: Vec<_> = parts.split("},{").map(|one| [field(one, "name"), field(one, "branch")]).collect();
    assert_eq!(kept, [["web", ""], ["server", "ms/fix-login"]], "{gone}");
    assert_eq!(parts.matches(r#""stash":"Moonship workspace \"Fix login\""#).count(), 2, "{gone}");
    assert!(whole.contains(r#""branch":"ms/fix-login""#), "{gone}");
    assert_eq!((stashed(&two.web), stashed(&two.server)), (vec!["draft".to_owned()], vec!["draft".to_owned()]));
    assert!(!two.host.ok(&["projects", "list"]).contains(&row));
    until(|| fs::read_dir(place.parent().unwrap()).unwrap().next().is_none());
}

/// What Git says of the inner one in the outer one's folder differs: it is
/// one it does not know, one it ignores, or a link it keeps.
#[test]
fn one_inside_another_is_deleted_by_itself_and_never_as_a_file_of_that() {
    for how in ["unknown", "ignored", "linked"] {
        let host = Host::new();
        let (app, engine) = (filled(&host, "code/app", "main"), filled(&host, "code/app/engine", "main"));
        match how {
            "ignored" => {
                fs::write(app.join(".gitignore"), "/engine/\n*.db\n").unwrap();
                git(&app, &["commit", "--quiet", "--all", "-m", "Ignore"]);
            }
            "linked" => {
                git(&app, &["-c", "advice.addEmbeddedRepo=false", "add", "engine"]);
                git(&app, &["commit", "--quiet", "-m", "Link"]);
            }
            _ => {}
        }
        let project = add(&host, &app);
        join_in(&host, &app, &engine);
        host.ok(&["projects", "create", &project, "Fix login"]);
        let place = place(&host, &project, "fix-login");
        let (outer, inner) = (place.join("app"), place.join("app/engine"));
        stands(&inner, &engine, "ms/fix-login", "main");
        assert_eq!(branch(&outer), "ms/fix-login");
        let row = id_of(&host.ok(&["projects", "list"]), &outer);
        for (folder, name) in [(&outer, "of-app"), (&inner, "of-engine")] {
            fs::write(folder.join(name), "draft\n").unwrap();
            fs::write(folder.join("rows.db"), name).unwrap();
        }
        let seen = host.ok(&["projects", "delete", &row]);
        assert!(seen.contains(r#""uncommitted":2,"#) && seen.contains(r#""lost":["app/rows.db","engine/rows.db"]"#), "{how}: {seen}");
        host.ok(&["projects", "delete", &row, field(&seen, "key")]);
        assert_eq!((stashed(&app), stashed(&engine)), (vec!["of-app".to_owned()], vec!["of-engine".to_owned()]), "{how}");
        assert!(!place.exists(), "{how}");
        for folder in [&app, &engine] {
            assert_eq!(says(folder, &["branch", "--format=%(refname:short)"]), "main", "{how}");
        }
        until(|| fs::read_dir(place.parent().unwrap()).unwrap().next().is_none());
    }
}

/// The drive of server is away, and a person adds the backup they have of it
/// here, of before the work was done.
#[test]
fn a_copy_added_while_the_original_is_away_takes_no_workspace_from_it() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let at = two.place("fix-login").join("server");
    let copy = two.server.with_file_name("backup");
    assert!(Command::new("cp").arg("-a").arg(&two.server).arg(&copy).status().unwrap().success());
    fs::write(at.join("fix"), "mine\n").unwrap();
    git(&at, &["add", "fix"]);
    git(&at, &["commit", "--quiet", "-m", "An hour of work"]);
    let mine = head(&at);
    let away = two.server.with_file_name("away");
    fs::rename(&two.server, &away).unwrap();
    let said = two.host.run(&["projects", "repositories", text(&two.web), "add", text(&copy)]);
    fs::rename(&away, &two.server).unwrap();
    let list = two.host.ok(&["projects", "repositories", text(&two.web)]);
    assert_eq!(head(&at), mine, "{said:?}\n{list}\n{}", fs::read_to_string(at.join(".git")).unwrap());
}

/// The same where server is a project of its own as well, which is in the
/// list by a workspace alone: what a person set for that project.
#[test]
fn a_copy_added_while_the_original_is_away_takes_no_settings_from_its_project() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let own = add(&two.host, &two.server);
    two.host.ok(&["projects", "create", &own, "Its own"]);
    two.host.ok(&["projects", "forget", &own]);
    two.host.ok(&["projects", "settings", text(&two.server), "cleanup-auto", "on"]);
    let root = || {
        let list = two.host.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).skip(1).find(|row| row.contains(r#""name":"Its own""#)).unwrap_or_else(|| panic!("{list}")).to_owned();
        field(&row, "root").to_owned()
    };
    assert_eq!(root(), text(&two.server));
    let copy = two.server.with_file_name("backup");
    assert!(Command::new("cp").arg("-a").arg(&two.server).arg(&copy).status().unwrap().success());
    let away = two.server.with_file_name("away");
    fs::rename(&two.server, &away).unwrap();
    let said = two.host.run(&["projects", "repositories", text(&two.web), "add", text(&copy)]);
    fs::rename(&away, &two.server).unwrap();
    let auto = |of: &Path| two.host.ok(&["projects", "cleanup", text(of)]);
    assert!(root() == text(&two.server) && auto(&two.server).contains(r#""auto":true"#), "{said:?}\n{}\n{}\n{}", root(), auto(&two.server), auto(&copy));
}

/// A repository got another name where it is kept, and so did its folder: the
/// way a person renames one. Git's own folder in it is the one it was.
#[test]
fn one_renamed_together_with_its_origin_is_the_one_it_was() {
    let two = Two::new();
    let hub = two.host.0.join("hub");
    fs::create_dir(&hub).unwrap();
    git(&two.server, &["clone", "--quiet", "--bare", ".", text(&hub.join("server.git"))]);
    git(&two.server, &["remote", "add", "origin", text(&hub.join("server.git"))]);
    two.create("Fix login", &[]);
    let (at, work) = (two.place("fix-login").join("server"), two.work("fix-login"));
    let api = two.server.with_file_name("api");
    fs::rename(hub.join("server.git"), hub.join("api.git")).unwrap();
    fs::rename(&two.server, &api).unwrap();
    git(&api, &["remote", "set-url", "origin", text(&hub.join("api.git"))]);
    let answer = two.host.ok(&["projects", "repositories", text(&two.web), "add", text(&api)]);
    let seen = two.host.run(&["projects", "delete", &work]);
    assert!(field(&answer, "added") == two.other && seen.status.success(), "{answer}\n{seen:?}\n{}", fs::read_to_string(at.join(".git")).unwrap());
}

/// server is a project of its own as well, and its folder moved. A person
/// adds it to web from where it is now, works on there, and then sees to
/// server itself.
#[test]
fn a_project_that_moved_is_found_and_joined_also_once_another_has_a_workspace_of_it() {
    let two = Two::new();
    let own = add(&two.host, &two.server);
    two.host.ok(&["projects", "create", &own, "Its own"]);
    two.host.ok(&["projects", "about", text(&two.server)]);
    let api = two.server.with_file_name("api");
    fs::rename(&two.server, &api).unwrap();
    two.host.ok(&["projects", "repositories", text(&two.web), "add", text(&api)]);
    two.host.ok(&["projects", "repositories", text(&two.web), "remove", &two.other]);
    let locate = || two.host.ok(&["projects", "locate", text(&two.server)]);
    let before = locate();
    assert!(before.contains(&format!(r#""found":"{}""#, api.display())), "{before}");
    two.create("Fix login", &[]);
    let after = locate();
    let said = two.host.run(&["projects", "relocate", text(&two.server), text(&api)]);
    assert!(before == after && said.status.success(), "{after}\n{said:?}");
}

/// The same where server is in the list by a workspace alone. Its own go with
/// it as well, and not only what web has of it.
#[test]
fn a_project_in_the_list_by_a_workspace_alone_is_joined_with_all_it_has() {
    let two = Two::new();
    two.create("Fix login", &[]);
    let own = add(&two.host, &two.server);
    two.host.ok(&["projects", "create", &own, "Its own"]);
    two.host.ok(&["projects", "about", text(&two.server)]);
    two.host.ok(&["projects", "forget", &own]);
    let list = two.host.ok(&["projects", "list"]);
    let its = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Its own""#)).unwrap_or_else(|| panic!("{list}"));
    let (its, api) = (PathBuf::from(field(its, "folder")), two.server.with_file_name("api"));
    fs::rename(&two.server, &api).unwrap();
    two.host.ok(&["projects", "repositories", text(&two.web), "add", text(&api)]);
    let said = two.host.run(&["projects", "relocate", text(&two.server), text(&api)]);
    let links = [&its, &two.place("fix-login").join("server")].map(|at| fs::read_to_string(at.join(".git")).unwrap());
    assert!(links.iter().all(|link| link.contains(text(&api))), "{said:?}\n{links:?}");
    let all = two.host.ok(&["projects", "repositories", text(&two.web)]);
    assert_eq!(ways(&all), [".", "../api"], "{all}");
}

/// The folder without Git that it was found in had moved before.
#[test]
fn one_that_moved_out_of_a_folder_that_had_moved_is_the_one_it_was() {
    let host = Host::new();
    for name in ["api", "web"] {
        filled(&host, &format!("acme/{name}"), "main");
    }
    let (acme, company) = (host.0.join("acme"), host.0.join("company"));
    let id = add(&host, &acme);
    host.ok(&["projects", "create", &id, "Fix login"]);
    let list = host.ok(&["projects", "list"]);
    let place = fs::read_dir(host.0.join("Moonship Workspaces")).unwrap().flatten().next().unwrap().path().join("fix-login");
    let work = id_of(&list, &place);
    fs::rename(&acme, &company).unwrap();
    let joined = host.ok(&["projects", "relocate", text(&acme), text(&company)]);
    assert!(joined.contains(r#""joined":2"#), "{joined}");
    let out = host.0.join("api-server");
    fs::rename(company.join("api"), &out).unwrap();
    let answer = host.ok(&["projects", "repositories", text(&company), "add", text(&out)]);
    let seen = host.run(&["projects", "delete", &work]);
    assert!(seen.status.success(), "{answer}\n{seen:?}\n{}", fs::read_to_string(place.join("api/.git")).unwrap());
}
