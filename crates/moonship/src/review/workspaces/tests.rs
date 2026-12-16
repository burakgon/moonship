use super::*;
use std::process::Command;

struct Example {
    home: PathBuf,
    root: String,
}
impl Example {
    fn new(committed: bool) -> Self {
        let mut seed = [0; 8];
        sys::random(&mut seed).unwrap();
        let home = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("ms-tree-{}", u64::from_le_bytes(seed)));
        let dir = home.join("Orbit 東京");
        fs::create_dir_all(&dir).unwrap();
        let root = dir.to_str().unwrap().into();
        let ex = Self { home, root };
        ex.git(&["init", "-q", "--initial-branch=main"]);
        if committed {
            ex.save("title", "before");
            ex.git(&["add", "title"]);
            ex.git(&["commit", "-qm", "First"]);
        }
        ex
    }
    fn git(&self, argv: &[&str]) -> String {
        let out = Command::new("/usr/bin/git")
            .current_dir(&self.root)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(argv)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn save(&self, file: &str, text: &str) {
        fs::write(Path::new(&self.root).join(file), text).unwrap();
    }
    fn list(&self) -> Project {
        describe(&self.root, &self.home).unwrap()
    }
    fn add(&self, base: Key, name: &str) -> Result<Checkout> {
        create(&self.root, &self.list(), &self.home, base, name)
    }
}
impl Drop for Example {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn clean_isolation_keeps_local_edits_secrets_and_index_in_the_primary_checkout() {
    let ex = Example::new(true);
    ex.save("title", "prepared");
    ex.git(&["add", "title"]);
    ex.save("title", "uncommitted");
    ex.save(".env", "ignored");
    let before = ex.git(&["status", "--porcelain"]);
    let p = ex.list();
    assert_eq!(p.checkouts.len(), 1);
    assert_eq!(p.bases[0].name, "main");
    let created = ex.add(p.bases[0].key, "change-title").unwrap();
    let other = Path::new(&created.path);
    assert_eq!(fs::read_to_string(other.join("title")).unwrap(), "before");
    assert!(!other.join(".env").exists());
    assert_eq!(created.branch, "ms/change-title");
    assert_ne!(other, Path::new(&ex.root));
    assert_eq!(ex.git(&["branch", "--show-current"]).trim(), "main");
    assert_eq!(before, ex.git(&["status", "--porcelain"]));
    assert_eq!(ex.list().checkouts.len(), 2);
    assert_eq!(checked(&ex.root, &ex.list(), created.key), Ok(&created));
    assert_eq!(ex.add(p.bases[0].key, "change-title"), Err(Issue::Conflict));
    assert!(other.join("title").exists());
    let linked = describe(&created.path, &ex.home).unwrap();
    assert_eq!(p.destination, linked.destination);
    assert_eq!(p.name, linked.name);
    assert_eq!(linked.checkouts.iter().filter(|c| c.current).count(), 1);
    assert_eq!(
        checked(&created.path, &linked, created.key),
        Err(Issue::Changed)
    );
}

#[test]
fn selecting_a_base_requires_its_current_hash_and_ignores_moved_or_unrelated_checkouts() {
    let ex = Example::new(true);
    ex.git(&["branch", "base"]);
    let stale = ex.list();
    ex.save("title", "later");
    ex.git(&["commit", "-qam", "next"]);
    assert_eq!(ex.add(stale.bases[0].key, "stale"), Err(Issue::Changed));
    assert_eq!(ex.add(stale.bases[1].key, "stale"), Err(Issue::Changed));
    let p = ex.list();
    let b = p.bases.iter().find(|b| b.name == "base").unwrap();
    let c = ex.add(b.key, "şifre-東京").unwrap();
    let other = Path::new(&c.path);
    assert_eq!(fs::read_to_string(other.join("title")).unwrap(), "before");
    fs::rename(other, ex.home.join("moved")).unwrap();
    assert_eq!(checked(&ex.root, &ex.list(), c.key), Err(Issue::Missing));
    let unrelated = Example::new(true);
    fs::create_dir(other).unwrap();
    fs::rename(Path::new(&unrelated.root).join(".git"), other.join(".git")).unwrap();
    assert_eq!(checked(&ex.root, &ex.list(), c.key), Err(Issue::Missing));
}

#[test]
fn a_workspace_never_repairs_existing_folders_or_follows_a_replaced_parent() {
    let ex = Example::new(true);
    let p = ex.list();
    let key = p.bases[0].key;
    let dir = ex.home.join("Moonship Workspaces");
    let other = ex.home.join("Private");
    fs::create_dir(&other).unwrap();
    std::os::unix::fs::symlink(&other, &dir).unwrap();
    assert_eq!(ex.add(key, "change"), Err(Issue::NoAccess));
    assert_eq!(other.read_dir().unwrap().count(), 0);
    fs::remove_file(&dir).unwrap();
    fs::create_dir_all(Path::new(&p.destination).join("change")).unwrap();
    assert_eq!(ex.add(key, "change"), Err(Issue::Conflict));
    assert_eq!(ex.git(&["branch", "--list", "ms/change"]), "");
    let inside = describe(&ex.root, Path::new(&ex.root)).unwrap();
    assert_eq!(
        create(&ex.root, &inside, Path::new(&ex.root), key, "change"),
        Err(Issue::InProject)
    );
}

#[test]
fn a_separate_task_starts_from_the_newest_copy_of_the_default_branch_whatever_is_checked_out() {
    let ex = Example::new(true);
    let default = || {
        let mut bases = ex.list().bases;
        mark_default(&ex.root, &mut bases);
        assert_eq!(bases[0].detail, "Current branch");
        assert!(bases.iter().filter(|b| b.detail == DEFAULT).count() <= 1);
        let found = bases.iter().find(|b| b.detail == DEFAULT).unwrap_or(&bases[0]);
        found.name.clone()
    };
    assert_eq!(default(), "main");
    let first = ex.git(&["rev-parse", "HEAD"]);
    ex.git(&["update-ref", "refs/remotes/origin/main", first.trim()]);
    assert_eq!(default(), "main", "the same commit");
    ex.git(&["switch", "-qc", "login"]);
    ex.save("title", "login");
    ex.git(&["commit", "-qam", "Login"]);
    assert_eq!(default(), "main", "not the unfinished work in this folder");
    // Somebody else's work, fetched and not pulled.
    ex.git(&["update-ref", "refs/remotes/origin/main", "login"]);
    assert_eq!(default(), "origin/main");
    ex.git(&["switch", "-q", "main"]);
    assert_eq!(default(), "origin/main", "main is checked out, and behind");
    ex.save("title", "mine");
    ex.git(&["commit", "-qam", "Not pushed"]);
    assert_eq!(default(), "main", "both have work of their own");
    // The remote says which one it is.
    ex.git(&["update-ref", "refs/remotes/origin/develop", "login"]);
    ex.git(&["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/develop"]);
    assert_eq!(default(), "origin/develop");
    ex.git(&["branch", "develop", "login"]);
    assert_eq!(default(), "develop");
    // No usual name: what is checked out here.
    for name in ["main", "develop"] {
        ex.git(&["update-ref", "-d", &format!("refs/remotes/origin/{name}")]);
    }
    ex.git(&["branch", "-m", "main", "trunk"]);
    ex.git(&["branch", "-D", "develop"]);
    assert_eq!(default(), "trunk");
    ex.git(&["switch", "-q", "--detach"]);
    assert_eq!(default(), "HEAD");
}

#[test]
fn an_unborn_project_can_be_opened_without_inventing_a_base() {
    let ex = Example::new(false);
    let p = ex.list();
    assert!(p.bases.is_empty() && p.checkouts[0].head.is_empty());
    assert!(checked(&ex.root, &p, p.checkouts[0].key).is_ok());
    assert_eq!(ex.add([0; 32], "something"), Err(Issue::NoHistory));
}

#[test]
fn a_saved_workspace_on_the_bridge_cannot_browse_or_relink_existing_checkouts() {
    use crate::wire::Request;
    let id = "0102030405060708090a0b0c0d0e0f10";
    let folder = "/home/test/Orbit";
    let saved = Call::saved(id, folder, "team/Orbit#8");
    let valid = [
        saved.clone(),
        saved.clone().with_default(),
        saved.clone().launch(Launch {
            target: Target::New { base: [2; 32], name: "orbit".into() },
            agent: "codex".into(),
        }),
        Call::saved(id, folder, "").launch(Launch { target: Target::Existing([1; 32]), agent: String::new() }),
    ];
    for call in valid {
        let req = Request::Workspace(call);
        let bytes = req.encode();
        assert_eq!(Request::decode(&bytes[4..]), Some(req));
    }
    for call in [
        saved.clone().browse(Browse::default()),
        saved.launch(Launch { target: Target::Existing([1; 32]), agent: String::new() }),
        Call::saved("project-name", folder, ""),
        Call::saved(id, folder, "team/Orbit#-1"),
        Call::saved(id, folder, "https://github.com/team/Orbit/issues/8"),
    ] {
        let bytes = Request::Workspace(call).encode();
        assert!(Request::decode(&bytes[4..]).is_none());
    }
}

#[test]
fn distinguish_draft_titles_from_the_only_names_allowed_on_the_wire() {
    use crate::wire::Request;
    assert_eq!(slug("  Plan / Bug + #18 🎉  "), "plan-bug-18");
    assert_eq!(slug("Yeni özelliği yaz"), "yeni-özelliği-yaz");
    assert!(slug(&"東京".repeat(100)).len() <= 64);
    let call = Call::list(7, "/home/alex");
    for (name, agent, ok) in [
        ("feature", "codex", true),
        ("title", "", true),
        ("..", "", false),
        ("", "", false),
        ("../dev", "", false),
        ("-arg", "", false),
        ("mine", "/bin/sh", false),
    ] {
        let req = Request::Workspace(call.clone().launch(Launch {
            target: Target::New {
                base: [8; 32],
                name: name.into(),
            },
            agent: agent.into(),
        }));
        let bytes = req.encode();
        assert!(bytes.len() <= 256);
        let result = Request::decode(&bytes[4..]);
        if ok {
            assert_eq!(result, Some(req))
        } else {
            assert!(result.is_none())
        }
        let mut trailing = bytes[4..].to_vec();
        trailing.push(0);
        assert!(Request::decode(&trailing).is_none());
    }
}

#[test]
fn project_browser_only_resolves_a_listed_folder_and_keeps_the_chosen_inode() {
    use std::os::unix::fs::symlink;
    let ex = Example::new(true);
    let name = "Orbit 東京";
    fs::create_dir(ex.home.join(".private")).unwrap();
    symlink(&ex.root, ex.home.join("shortcut")).unwrap();
    let root = Browse::default();
    let list = root.resolve(&ex.home, &ex.root).unwrap();
    assert!(list.items.contains(&(name.into(), true)));
    assert!(
        !list
            .items
            .iter()
            .any(|(n, _)| n == "shortcut" || n.starts_with('.'))
    );
    let mut browse = Browse {
        steps: vec![name.into()],
        ..Default::default()
    };
    let result = browse.resolve(&ex.home, &ex.root).unwrap();
    assert!(result.git);
    assert_eq!(result.path, ex.root);
    browse.open = Some(result.key);
    let req = crate::wire::Request::Workspace(Call::list(7, &ex.root).browse(browse.clone()));
    let encoded = req.encode();
    assert_eq!(crate::wire::Request::decode(&encoded[4..]), Some(req));
    fs::rename(&ex.root, ex.home.join("old")).unwrap();
    fs::create_dir(&ex.root).unwrap();
    assert_eq!(browse.resolve(&ex.home, &ex.root), Err(Issue::Changed));
    for invalid in [".private", "shortcut", "../Documents", "/", "..", ""] {
        let browse = Browse {
            steps: vec![invalid.into()],
            ..Default::default()
        };
        assert!(browse.resolve(&ex.home, &ex.root).is_err());
    }
}
