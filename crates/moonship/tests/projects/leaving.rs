//! A project leaves Moonship: what goes is told first, then all of it goes
//! in one request, and nothing on the disk.
use super::*;

/// The Terminals of a computer, by their numbers.
fn open(host: &Host) -> Vec<String> {
    host.ok(&["layout"]).lines().filter_map(|line| line.trim().strip_prefix("tab ")).map(str::to_owned).collect()
}

/// A project with a workspace that Moonship made for it, a shell in each,
/// and something changed on two tabs of its settings.
struct Orbit {
    root: String,
    ids: [String; 2],
    made: PathBuf,
    terminals: [String; 2],
}

impl Orbit {
    fn on(host: &Host) -> Self {
        let (repo, main) = host.saved_repo();
        let root = repo.to_str().unwrap().to_owned();
        host.ok(&["projects", "create", &main, "Fix login"]);
        let list = host.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Fix login""#)).unwrap();
        let (id, made) = (row[..32].to_owned(), PathBuf::from(field(row, "folder")));
        let theirs = open(host).pop().unwrap();
        let opened = host.ok(&["projects", "open", &main]);
        let own = integer(&opened, "terminal").to_string();
        host.ok(&["projects", "settings", &root, "variable", "API_URL=https://x.test"]);
        host.ok(&["projects", "settings", &root, "color", "green"]);
        Self { root, ids: [main, id], made, terminals: [own, theirs] }
    }

    /// What a look tells, but for its key.
    fn told(&self) -> String {
        let ([main, other], [own, theirs]) = (&self.ids, &self.terminals);
        format!(r#""workspaces":["{main}","{other}"],"terminals":[{own},{theirs}],"settings":["variables","name-and-mark"],"variables":1}}"#)
    }
}

#[test]
fn a_project_leaves_in_one_request_with_its_tabs_its_rows_and_its_settings() {
    let host = Host::new();
    let orbit = Orbit::on(&host);
    let elsewhere = host.ok(&["open", "--", "cat"]);
    let before = host.ok(&["projects", "list"]);
    let look = || host.ok(&["projects", "remove", &orbit.root, "--look"]);
    let first = look();
    assert!(first.ends_with(&orbit.told()), "{first}");
    assert_eq!((look(), host.ok(&["projects", "list"])), (first.clone(), before), "a look changes nothing");

    // Since then a tab opened, then a setting changed: nothing goes.
    let act = |key: &str| host.run(&["projects", "remove", &orbit.root, key]);
    let refused = |key: &str| {
        let out = act(key);
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("This project changed. Look again at what would go."), "{out:?}");
    };
    let more = integer(&host.ok(&["projects", "open", &orbit.ids[0]]), "terminal").to_string();
    refused(field(&first, "key"));
    host.ok(&["close", &more]);
    until(|| !open(&host).contains(&more));
    host.ok(&["projects", "settings", &orbit.root, "variable", "API_URL=https://y.test"]);
    refused(field(&first, "key"));
    assert!(orbit.terminals.iter().all(|id| open(&host).contains(id)));

    let again = look();
    let out = act(field(&again, "key"));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim_end(), r#"{"version":1,"removed":2,"closed":2}"#, "{out:?}");
    let list = host.ok(&["projects", "list"]);
    assert!(orbit.ids.iter().all(|id| !list.contains(id)), "{list}");
    assert_eq!(open(&host), [elsewhere]);
    let settings = std::fs::read_to_string(host.0.join("state/restore.projects.settings")).unwrap();
    assert!(!settings.contains("API_URL") && !settings.contains("green"), "{settings}");
    // Its folders stay, and Git knows the one of the workspace.
    let worktrees = Command::new(crate::which::git()).current_dir(&orbit.root).args(["worktree", "list"]).output().unwrap();
    assert!(String::from_utf8_lossy(&worktrees.stdout).contains(orbit.made.to_str().unwrap()), "{worktrees:?}");
    assert!(orbit.made.join(".git").exists());
}

/// None of its tabs closes where one of its rows is not as it was seen.
#[test]
fn the_tabs_of_a_project_that_leaves_close_together_or_not_at_all() {
    let host = Host::new();
    let orbit = Orbit::on(&host);
    let ([main, other], [own, theirs]) = (&orbit.ids, &orbit.terminals);
    let said = host.core(&["leaving", main, own, other, &format!("{theirs},99")]);
    assert!(String::from_utf8_lossy(&said).contains("This workspace changed."), "{}", String::from_utf8_lossy(&said));
    assert_eq!(open(&host).len(), 2);
}

/// A phone of before sends the one request it knows, which closes nothing.
#[test]
fn a_project_leaves_without_a_look_only_once_its_tabs_are_closed() {
    let host = Host::new();
    let orbit = Orbit::on(&host);
    let remove = ["projects", "remove", &orbit.root];
    assert!(host.fails(&remove).contains("Close the project’s Terminals first: 2 are open."));
    host.ok(&["close", &orbit.terminals[0]]);
    until(|| open(&host).len() == 1);
    assert!(host.fails(&remove).contains("Close the project’s Terminal first: 1 is open."));
    host.ok(&["close", &orbit.terminals[1]]);
    until(|| open(&host).is_empty());
    assert_eq!(host.ok(&remove), r#"{"version":1,"removed":2}"#);
    assert!(host.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
    assert!(host.fails(&["projects", "remove", &orbit.root, "--look"]).contains("This project is not in Moonship."));
}

#[test]
fn a_project_of_another_computer_leaves_it_the_same_way() {
    let (here, there) = (Host::new(), Host::new());
    let orbit = Orbit::on(&there);
    here.bridge_to(&there);
    let remove = |last: &str| here.ok(&["--on", "studio", "projects", "remove", &orbit.root, last]);
    let look = remove("--look");
    assert!(look.ends_with(&orbit.told()), "{look}");
    assert_eq!(remove(field(&look, "key")), r#"{"version":1,"removed":2,"closed":2}"#);
    assert!(there.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
    assert!(orbit.made.join(".git").exists());
}

/// Each piece of work in a project's own folder stays a row of it once it is
/// closed: after some months there are hundreds, and the project can still be
/// taken out.
#[test]
fn a_project_with_a_long_past_can_be_taken_out() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::new();
    let (repo, _) = host.saved_repo();
    let root = repo.to_str().unwrap();
    host.ok(&["shutdown"]);
    // `restore.projects.names` as the Core writes it: no name a person gave,
    // then those that share the project's folder.
    let word = |out: &mut Vec<u8>, text: &str| {
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(text.as_bytes());
    };
    let names = |count: u32| {
        let mut body = vec![1];
        body.extend(0_u32.to_le_bytes());
        body.extend(count.to_le_bytes());
        for n in 1..=count {
            for text in [&format!("{n:032x}"), root, "doing", "", &format!("Work {n}")] {
                word(&mut body, text);
            }
        }
        body.extend(0_u32.to_le_bytes());
        [&(body.len() as u32).to_le_bytes()[..], &body].concat()
    };
    let file = host.0.join("state/restore.projects.names");
    for count in [700, 900] {
        let _ = std::fs::remove_file(host.0.join("state/restore.projects.names.flushed"));
        std::fs::write(&file, names(count)).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert!(host.ok(&["projects", "list"]).contains(&format!("Work {count}")));
        let look = host.ok(&["projects", "remove", root, "--look"]);
        let out = host.run(&["projects", "remove", root, field(&look, "key")]);
        assert!(out.status.success(), "{count} pieces of closed work: {}", String::from_utf8_lossy(&out.stderr));
        assert!(host.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
        host.ok(&["projects", "add", root]);
        host.ok(&["shutdown"]);
    }
}
