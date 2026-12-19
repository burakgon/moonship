//! The watcher of pull requests looks in a process of its own: what GitHub
//! answers can end that process, never the Core.
use super::*;

/// GitHub CLI as a broken connection or a broken GitHub would answer: JSON
/// cut short, nothing at all, a line of 200 KB, one after the other.
const RUBBISH_GH: &str = r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
cat > /dev/null
n=$(cat "$HOME/looks" 2>/dev/null || echo 0)
n=$((n + 1))
echo "$n" > "$HOME/looks"
case $((n % 3)) in
    1) printf '{"data":{"repository":{"pullRequest":{"id":"PR_1","number":12,"title":"Sea' ;;
    2) ;;
    0) head -c 200000 /dev/zero | tr '\000' '{' ;;
esac
"#;

#[test]
fn rubbish_from_github_leaves_the_core_answering_and_the_note_as_it_was() {
    let host = Host::new();
    let folder = host.repo();
    git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    git(&folder, &["switch", "-c", "topic"]);
    host.install("bin/gh", RUBBISH_GH);
    // The Core that starts here looks every second.
    let added = host.command(&["projects", "add", folder.to_str().unwrap()]).env("MOONSHIP_PULL_WATCH", "1").output().unwrap();
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let id = field(std::str::from_utf8(&added.stdout).unwrap(), "id").to_owned();
    // What it saw before, with the eye open: a look with an answer would
    // write it anew.
    let note = host.0.join(format!("state/restore.projects.{id}.pull"));
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    let before = r#"{"version":1,"repo":"team/Orbit","branch":"topic","number":12,"title":"Search","url":"https://github.com/team/Orbit/pull/12","state":"open","checks":"failing","failed":["CI / test"],"conflict":false,"review":"","open":0,"head":"abc","said":[],"seen":1,"watch":true,"told":[],"event":3,"what":"failing","news":"","streak":0}"#;
    std::fs::write(&note, before).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    // A workspace is looked at while it has a Terminal.
    host.ok(&["projects", "open", &id]);
    // The Core that ran then runs after: one its Keeper started anew would
    // answer as well, with every client cut off meanwhile.
    let core = || std::fs::read_to_string(host.0.join("r/core.pid")).unwrap();
    let running = core();
    let looks = || std::fs::read_to_string(host.0.join("looks")).ok().and_then(|n| n.trim().parse::<u32>().ok()).unwrap_or(0);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(40);
    while looks() < 4 {
        assert!(std::time::Instant::now() < end, "the watcher asked GitHub {} times", looks());
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let list = host.ok(&["projects", "list"]);
    assert_eq!(core(), running);
    assert!(list.contains(&id), "{list}");
    assert_eq!(std::fs::read_to_string(&note).unwrap(), before);
    let pulls = host.ok(&["projects", "pulls"]);
    assert!(pulls.contains(r#""number":12"#), "{pulls}");
}
