use super::super::tests::Lab;
use super::*;

/// Another computer's repository of the same project, as it was cloned.
fn cloned(of: &Lab, name: &str) -> Lab {
    let there = Lab::new(name);
    there.git(&["remote", "add", "origin", of.dir.to_str().unwrap()]);
    there.git(&["fetch", "-q", "origin"]);
    there.git(&["reset", "-q", "--hard", "origin/main"]);
    there
}

fn repo(lab: &Lab) -> Repo {
    Repo::of(&lab.dir).unwrap()
}

/// The bundle that `from` packs for what `there` has, and what it tells of it.
fn packed(from: &Lab, there: &Lab, without: &[&str]) -> (PathBuf, Code, Stood) {
    let bundle = from.dir.with_extension("bundle");
    let _ = std::fs::remove_file(&bundle);
    let without: Vec<String> = without.iter().map(|path| (*path).to_owned()).collect();
    let (code, stood) = repo(from).pack("carry-1", &without, &repo(there).tips(), &bundle).unwrap();
    (bundle, code, stood)
}

fn none(_: &Path) -> Option<Stood> {
    None
}

fn names(repo: &Repo) -> String {
    repo.text(&["for-each-ref", "refs/moonship"], &[]).unwrap()
}

/// All a person sees of a work tree: its branch, its newest commits, what is
/// staged, what is not, and the files that are new.
fn seen(folder: &Path) -> [String; 4] {
    let repo = Repo::of(folder).unwrap();
    let text = |args: &[&str]| repo.text(args, &[]).unwrap();
    [text(&["log", "--format=%H %s"]), text(&["diff", "--cached"]), text(&["diff"]), text(&["status", "--porcelain", "--untracked-files=all"])]
}

/// Work of every kind on the branch `fix`: two commits, a file staged and
/// changed again since, one removed, a program, a link and new files.
fn works(lab: &Lab) {
    lab.git(&["checkout", "-q", "-b", "fix"]);
    lab.write("src/b.rs", "fn b() {}\n");
    lab.write("run.sh", "echo one\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "second"]);
    lab.write("src/b.rs", "fn b() { committed }\r\n");
    lab.git(&["commit", "-q", "-a", "-m", "third"]);
    lab.write("src/a.rs", "fn a() { staged }\n");
    lab.git(&["add", "src/a.rs"]);
    lab.write("src/a.rs", "fn a() { staged and more }\n");
    std::fs::remove_file(lab.dir.join("README")).unwrap();
    lab.write("notes/new file.txt", "as it is\n");
    std::os::unix::fs::symlink("src/a.rs", lab.dir.join("link")).unwrap();
    std::fs::set_permissions(lab.dir.join("run.sh"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    lab.write("target/out", "never goes");
}

#[test]
fn all_the_work_in_a_repository_is_in_another_one_as_it_was() {
    let (here, there) = (Lab::new("far-here"), Lab::new("far-there"));
    let there = { drop(there); cloned(&here, "far-there") };
    works(&here);
    let was = seen(&here.dir);
    let (bundle, code, _) = packed(&here, &there, &[]);
    assert_eq!((code.branch.as_str(), code.staged.is_some()), ("fix", true));
    // Nothing of the packing is left, and nothing of the person's is another.
    assert_eq!((names(&repo(&here)), seen(&here.dir)), (String::new(), was.clone()));
    let far = repo(&there);
    let before = seen(&there.dir);
    far.unpack("carry-1", &bundle, &code).unwrap();
    assert_eq!(far.finds_place(&code, none, |_| true), Place::New { branch: "fix".into(), there: None });
    let folder = there.dir.with_extension("fix");
    there.git(&["worktree", "add", "-q", "-b", "fix", folder.to_str().unwrap(), &code.head]);
    assert_eq!(far.land("carry-1", &folder, &code, &[]).unwrap(), Vec::<String>::new());
    assert_eq!(seen(&folder), was);
    let read = |path: &str| std::fs::read(folder.join(path)).unwrap();
    assert_eq!((read("src/b.rs"), read("notes/new file.txt")), (b"fn b() { committed }\r\n".to_vec(), b"as it is\n".to_vec()));
    assert_eq!(std::fs::read_link(folder.join("link")).unwrap(), Path::new("src/a.rs"));
    assert!(!folder.join("target").exists() && !folder.join("README").exists());
    far.over("carry-1");
    assert_eq!((names(&far), seen(&there.dir)), (String::new(), before));
}

#[test]
fn the_folder_that_has_the_branch_takes_it_only_where_it_has_nothing_of_its_own() {
    let here = Lab::new("far-own");
    let there = cloned(&here, "far-own-there");
    here.write("src/a.rs", "fn a() { second }\n");
    here.git(&["commit", "-q", "-a", "-m", "second"]);
    here.write("wip.txt", "not committed\n");
    let (bundle, code, _) = packed(&here, &there, &[]);
    let far = repo(&there);
    far.unpack("carry-1", &bundle, &code).unwrap();
    let place = |rests: bool| far.finds_place(&code, none, |_| rests);
    let itself = Place::There(there.dir.canonicalize().unwrap());
    let beside = Place::New { branch: "main-2".into(), there: None };
    assert_eq!(place(true), itself);
    // Somebody works there, something is not committed there, something is
    // staged there, and something is committed that is in nothing that comes.
    assert_eq!(place(false), beside);
    there.write("other.txt", "theirs\n");
    assert_eq!(place(true), beside);
    there.git(&["add", "other.txt"]);
    assert_eq!(place(true), beside);
    there.git(&["commit", "-q", "-m", "theirs"]);
    there.git(&["branch", "main-2"]);
    assert_eq!(place(true), Place::New { branch: "main-3".into(), there: None });
    there.git(&["reset", "-q", "--hard", "HEAD^"]);
    assert_eq!(place(true), itself);
    assert_eq!(far.land("carry-1", &there.dir, &code, &[]).unwrap(), Vec::<String>::new());
    assert_eq!(seen(&there.dir), seen(&here.dir));
    assert_eq!(there.git(&["branch", "--show-current"]), "main");
}

#[test]
fn a_branch_nobody_has_checked_out_goes_on_from_there_where_all_of_it_is_in_what_comes() {
    let here = Lab::new("far-behind");
    let there = cloned(&here, "far-behind-there");
    works(&here);
    there.git(&["branch", "fix"]);
    let tip = there.git(&["rev-parse", "fix"]);
    let (bundle, code, _) = packed(&here, &there, &[]);
    let far = repo(&there);
    far.unpack("carry-1", &bundle, &code).unwrap();
    assert_eq!(far.finds_place(&code, none, |_| true), Place::New { branch: "fix".into(), there: Some(tip.clone()) });
    // Its name is free for the folder that is made with it, and is where it
    // was again where none was.
    assert!(far.frees("fix", &tip) && !far.frees("fix", &tip));
    far.gives_back("fix", &tip);
    assert_eq!(there.git(&["rev-parse", "fix"]), tip);
    // One of the server's that is known there is followed as it was here. One
    // that nobody fetched there is known to be where it was known here, and one
    // of which nothing is known is not followed.
    let followed = |branch: &str| far.text(&["rev-parse", "--abbrev-ref", &format!("{branch}@{{upstream}}")], &[]).ok();
    let follows = |name: &str, sent: Option<&str>| Code { follows: name.into(), sent: sent.map(str::to_owned), ..code.clone() };
    there.git(&["update-ref", "refs/remotes/origin/fix", &tip]);
    far.follow_as("fix", &follows("fix", None));
    assert_eq!(followed("fix").as_deref(), Some("origin/fix"));
    far.follow_as("main", &follows("gone", None));
    far.follow_as("main", &follows("gone", Some("0".repeat(40).as_str())));
    assert_eq!(followed("main"), None);
    far.follow_as("main", &follows("new", Some(tip.as_str())));
    assert_eq!((followed("main").as_deref(), there.git(&["rev-parse", "origin/new"])), (Some("origin/new"), tip));
    // A commit without a branch is given none here.
    here.git(&["checkout", "-q", "--detach"]);
    let (_, code, _) = packed(&here, &there, &[]);
    assert_eq!((code.branch.as_str(), far.finds_place(&code, none, |_| true)), ("", Place::New { branch: String::new(), there: None }));
}

#[test]
fn what_comes_back_goes_into_the_folder_it_left_where_that_is_as_it_was() {
    let here = Lab::new("far-back");
    let there = cloned(&here, "far-back-there");
    here.write("wip.txt", "begun here\n");
    here.write("deploy.pem", "a key\n");
    let (bundle, code, stood) = packed(&here, &there, &["deploy.pem"]);
    assert_eq!((stood.folder.as_path(), stood.kept.as_slice(), code.left.as_slice()), (here.dir.canonicalize().unwrap().as_path(), &["deploy.pem".to_owned()][..], &["deploy.pem".to_owned()][..]));
    let far = repo(&there);
    far.unpack("carry-1", &bundle, &code).unwrap();
    far.land("carry-1", &there.dir, &code, &[]).unwrap();
    far.over("carry-1");
    // The key stayed, and nothing over there is called so.
    assert_eq!((there.read("wip.txt").as_deref(), there.read("deploy.pem")), (Some("begun here\n"), None));
    there.write("wip.txt", "gone on there\n");
    there.git(&["add", "wip.txt"]);
    there.git(&["commit", "-q", "-m", "there"]);
    there.write("more.txt", "and more\n");
    let (bundle, code, _) = packed(&there, &here, &[]);
    let home = repo(&here);
    home.unpack("carry-1", &bundle, &code).unwrap();
    let known = |folder: &Path| Some(stood.clone()).filter(|stood| stood.folder == folder);
    assert_eq!(home.finds_place(&code, none, |_| true), Place::New { branch: "main-2".into(), there: None }, "it is not known how it was left");
    here.write("wip.txt", "changed since\n");
    assert_eq!(home.finds_place(&code, known, |_| true), Place::New { branch: "main-2".into(), there: None });
    here.write("wip.txt", "begun here\n");
    assert_eq!(home.finds_place(&code, known, |_| true), Place::There(here.dir.canonicalize().unwrap()));
    assert_eq!(home.land("carry-1", &here.dir, &code, &stood.kept).unwrap(), Vec::<String>::new());
    assert_eq!((here.read("wip.txt").as_deref(), here.read("more.txt").as_deref(), here.read("deploy.pem").as_deref()), (Some("gone on there\n"), Some("and more\n"), Some("a key\n")));
    assert_eq!((here.git(&["rev-parse", "HEAD"]), here.git(&["status", "--porcelain"])), (code.head, "?? deploy.pem\n?? more.txt".into()));
}

#[test]
fn nothing_goes_from_what_is_not_settled_and_nothing_is_taken_in_that_is_not_whole() {
    let here = Lab::new("far-not");
    let there = cloned(&here, "far-not-there");
    let far = repo(&there);
    here.write("src/a.rs", "fn a() { second }\n");
    here.git(&["commit", "-q", "-a", "-m", "second"]);
    let (bundle, code, _) = packed(&here, &there, &[]);
    // Cut off on its way, and of a repository that has not what it goes on from.
    let bytes = std::fs::read(&bundle).unwrap();
    let short = here.dir.with_extension("short");
    std::fs::write(&short, &bytes[..bytes.len() - 40]).unwrap();
    let before = seen(&there.dir);
    assert!(far.unpack("carry-1", &short, &code).is_err());
    let other = Lab::new("far-not-other");
    other.write("README", "of another\n");
    other.git(&["commit", "-q", "-a", "--amend", "-m", "another beginning"]);
    other.git(&["reflog", "expire", "--expire=now", "--all"]);
    other.git(&["prune", "--expire=now"]);
    assert_eq!(repo(&other).unpack("carry-1", &bundle, &code).unwrap_err(), "The code does not fit the repository there. Fetch there first, then try again.");
    assert_eq!((names(&far), names(&repo(&other)), seen(&there.dir)), (String::new(), String::new(), before));
    // In the middle of a merge with a conflict, and without any commit.
    here.git(&["checkout", "-q", "-b", "side", "HEAD^"]);
    here.write("src/a.rs", "fn a() { side }\n");
    here.git(&["commit", "-q", "-a", "-m", "side"]);
    assert!(repo(&here).text(&["merge", "main"], &[]).is_err());
    assert_eq!(repo(&here).can_go().unwrap_err(), "Finish or abort the merge or rebase here first.");
    let empty = here.dir.with_extension("empty");
    std::fs::create_dir_all(&empty).unwrap();
    super::super::tests::own_git(std::process::Command::new(crate::review::ship::which::git()).current_dir(&empty).args(["init", "-q"])).status().unwrap();
    assert_eq!(Repo::of(&empty).unwrap().can_go().unwrap_err(), "Nothing is committed in this repository yet. Commit once, then it can go.");
}
