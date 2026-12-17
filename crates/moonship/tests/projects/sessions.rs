//! Sessions backed by home-anchored workspaces: creation, live working
//! directory inheritance, auto-removal on close, and rename mirroring.
use super::*;
use std::fs;
use std::path::Path;

fn folder_of(host: &Host, terminal: u64) -> String {
    let id = terminal.to_string();
    let expected_marker = host.0.join(format!("pwd-{terminal}"));
    host.ok(&["write", &id, &format!("pwd > '{}'\n", expected_marker.display())]);
    until(|| expected_marker.is_file() && fs::read_to_string(&expected_marker).is_ok_and(|s| s.ends_with('\n')));
    let got = fs::read_to_string(&expected_marker).unwrap().trim().to_owned();
    let _ = fs::remove_file(&expected_marker);
    got
}

fn canonical(path: &Path) -> String {
    path.canonicalize().unwrap().to_str().unwrap().to_owned()
}

#[test]
fn sessions_create_numbered_home_rows_without_duplicating_or_polluting_catalog() {
    let host = Host::new();
    let scratch = host.0.join("Downloads");
    fs::create_dir(&scratch).unwrap();
    let custom = host.0.join("code");
    fs::create_dir(&custom).unwrap();
    fs::create_dir_all(host.0.join("config")).unwrap();
    fs::write(host.0.join("config/settings"), format!("folder = {}\n", custom.display())).unwrap();

    let empty = host.ok(&["projects", "list"]);
    assert!(empty.contains(r#""sessions":true"#), "{empty}");

    // First session with no --cwd starts in configured settings.folder, anchored to ~.
    let first = host.ok(&["projects", "session"]);
    assert_eq!(field(&first, "name"), "Session 1");
    let t1 = integer(&first, "terminal");
    assert_eq!(folder_of(&host, t1), canonical(&custom));

    let list = host.ok(&["projects", "list"]);
    assert_eq!(list.matches(r#""id":"#).count(), 1, "expected one row: {list}");
    assert!(list.contains(r#""name":"Session 1""#), "{list}");
    assert!(list.contains(r#""session":true"#), "{list}");
    assert!(list.contains(&format!(r#""folder":"{}""#, host.0.display())), "{list}");

    // Second session with --cwd starts in Downloads without adding Downloads to the catalog.
    let second = host.ok(&["projects", "session", "--cwd", scratch.to_str().unwrap()]);
    assert_eq!(field(&second, "name"), "Session 2");
    let t2 = integer(&second, "terminal");
    assert_eq!(folder_of(&host, t2), canonical(&scratch));

    let list = host.ok(&["projects", "list"]);
    assert_eq!(list.matches(r#""id":"#).count(), 2, "{list}");
    assert!(list.contains(r#""name":"Session 2""#), "{list}");
    assert!(list.contains(r#""additional":true"#), "{list}");
    assert!(!list.contains("Downloads"), "Downloads polluted catalog: {list}");
    assert!(!list.contains("code"), "settings.folder polluted catalog: {list}");
}

#[test]
fn closing_last_tab_auto_removes_session_but_keeps_project_and_git_home_base() {
    let host = Host::new();
    let (_, project_id) = host.saved_repo();
    let proj_tab = integer(&host.ok(&["projects", "open", &project_id]), "terminal");

    let s1 = host.ok(&["projects", "session"]);
    let ws1 = field(&s1, "workspace").to_owned();
    let t1a = integer(&s1, "terminal");
    let t1b = integer(&host.ok(&["projects", "open", &ws1]), "terminal");

    let s2 = host.ok(&["projects", "session"]);
    let ws2 = field(&s2, "workspace").to_owned();
    let t2 = integer(&s2, "terminal");

    // Closing one of two tabs keeps Session 1.
    host.ok(&["close", &t1a.to_string()]);
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&ws1), "Session 1 should remain with one tab open: {list}");

    // Closing the last tab of Session 1 (base ~ row) removes it without touching ~
    // or corrupting Session 2's name/additional flag.
    host.ok(&["close", &t1b.to_string()]);
    assert!(host.0.is_dir(), "home directory must never be deleted");
    let list = host.ok(&["projects", "list"]);
    assert!(!list.contains(&ws1), "Session 1 should be auto-removed: {list}");
    assert!(list.contains(&ws2) && list.contains(r#""name":"Session 2""#), "{list}");
    assert!(list.contains(r#""additional":true"#), "Session 2 must keep additional flag: {list}");

    // Closing the last tab of Session 2 removes it too.
    host.ok(&["close", &t2.to_string()]);
    let list = host.ok(&["projects", "list"]);
    assert!(!list.contains(&ws2), "Session 2 should be auto-removed: {list}");

    // Closing the last tab of a project workspace keeps it saved.
    host.ok(&["close", &proj_tab.to_string()]);
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&project_id), "project workspace must stay: {list}");

    // When ~ itself is a Git repo (dotfiles), base ~ is kept on close while
    // additional Session rows are still auto-removed.
    let dotfiles = Host::new();
    git(&dotfiles.0, &["init", "--quiet", "-b", "main"]);
    git(&dotfiles.0, &["commit", "--quiet", "--allow-empty", "-m", "init"]);
    let base_list = dotfiles.ok(&["projects", "add", "~"]);
    let base_id = field(&base_list, "id").to_owned();
    let base_t = integer(&dotfiles.ok(&["projects", "open", &base_id]), "terminal");
    let gs = dotfiles.ok(&["projects", "session"]);
    let gs_id = field(&gs, "workspace").to_owned();
    let gs_t = integer(&gs, "terminal");
    assert_ne!(base_id, gs_id);

    dotfiles.ok(&["close", &base_t.to_string()]);
    dotfiles.ok(&["close", &gs_t.to_string()]);
    let after = dotfiles.ok(&["projects", "list"]);
    assert!(after.contains(&base_id), "base Git home workspace must stay: {after}");
    assert!(!after.contains(&gs_id), "additional Session in Git home must be removed: {after}");
}

#[test]
fn open_share_and_split_honor_live_cwd_and_fall_back_when_missing() {
    let host = Host::new();
    let (repo, project_id) = host.saved_repo();
    let sub = repo.join("nested");
    fs::create_dir(&sub).unwrap();
    let missing = host.0.join("does-not-exist");

    // open --cwd in subdir, missing falls back to saved repo folder.
    let t_sub = integer(&host.ok(&["projects", "open", &project_id, "--cwd", sub.to_str().unwrap()]), "terminal");
    assert_eq!(folder_of(&host, t_sub), canonical(&sub));
    let t_fallback = integer(&host.ok(&["projects", "open", &project_id, "--cwd", missing.to_str().unwrap()]), "terminal");
    assert_eq!(folder_of(&host, t_fallback), canonical(&repo));

    // share --cwd in subdir.
    let shared = host.ok(&["projects", "share", &project_id, "Side", "--cwd", sub.to_str().unwrap()]);
    let t_shared = integer(&shared, "terminal");
    assert_eq!(folder_of(&host, t_shared), canonical(&sub));

    // Split (Request::Beside, tag 27) inherits live cd cwd while staying in the same workspace.
    let other = host.0.join("elsewhere");
    fs::create_dir(&other).unwrap();
    host.ok(&["write", &t_fallback.to_string(), &format!("cd '{}'\n", other.display())]);
    until(|| folder_of(&host, t_fallback) == canonical(&other));

    let mut frame = vec![27u8];
    frame.extend((t_fallback as u32).to_le_bytes());
    frame.extend(0u32.to_le_bytes()); // Side::Right
    frame.extend(1u32.to_le_bytes()); // argv = ["/bin/sh"]
    frame.extend(7u32.to_le_bytes());
    frame.extend(b"/bin/sh");
    frame.extend(0u32.to_le_bytes()); // empty cwd
    frame.extend(0u32.to_le_bytes()); // empty env
    let reply = Host::send(&host.0.join("r/core.sock"), &frame).read();
    assert_eq!(reply[0], 1, "expected Reply::Opened, got {reply:?}");
    let t_split = u32::from_le_bytes(*reply[1..5].first_chunk().unwrap()) as u64;
    assert_eq!(folder_of(&host, t_split), canonical(&other));
    let list = host.ok(&["projects", "list"]);
    let proj_slice = list.split(&project_id).nth(1).unwrap().split('}').next().unwrap();
    assert!(proj_slice.contains(&t_split.to_string()), "split must remain in project workspace: {proj_slice}");
}

#[test]
fn terminal_rename_mirrors_only_into_auto_named_non_helper_sessions() {
    let host = Host::new();
    let s1 = host.ok(&["projects", "session"]);
    let ws1 = field(&s1, "workspace").to_owned();
    let t1 = integer(&s1, "terminal");

    // Helper terminal renaming must NOT rename the Session.
    let mut helper_frame = vec![34u8];
    helper_frame.extend((t1 as u32).to_le_bytes());
    helper_frame.extend(1u32.to_le_bytes()); // argv = ["/bin/sh"]
    helper_frame.extend(7u32.to_le_bytes());
    helper_frame.extend(b"/bin/sh");
    helper_frame.extend(0u32.to_le_bytes());
    helper_frame.extend(0u32.to_le_bytes());
    helper_frame.extend(0u32.to_le_bytes());
    let helper_reply = Host::send(&host.0.join("r/core.sock"), &helper_frame).read();
    assert_eq!(helper_reply[0], 1, "expected Reply::Opened, got {helper_reply:?}");
    let th = u32::from_le_bytes(*helper_reply[1..5].first_chunk().unwrap()) as u64;
    host.ok(&["rename", &th.to_string(), "Helper task"]);
    assert!(host.ok(&["projects", "list"]).contains(r#""name":"Session 1""#));

    // Auto-named Session mirrors primary terminal rename.
    host.ok(&["rename", &t1.to_string(), "Fix auth"]);
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""name":"Fix auth""#), "{list}");

    // Once manually/custom named, subsequent terminal rename does NOT overwrite it.
    host.ok(&["rename", &t1.to_string(), "Second title"]);
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""name":"Fix auth""#), "custom name was overwritten: {list}");

    // Name collision appends " 2".
    let s2 = host.ok(&["projects", "session"]);
    let t2 = integer(&s2, "terminal");
    host.ok(&["rename", &t2.to_string(), "Fix auth"]);
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""name":"Fix auth 2""#), "expected suffixed name on conflict: {list}");

    // Explicitly resetting to a non-auto name still protects ws1.
    host.ok(&["projects", "rename", &ws1, "Pinned name"]);
    host.ok(&["rename", &t1.to_string(), "Ignored"]);
    assert!(host.ok(&["projects", "list"]).contains(r#""name":"Pinned name""#));
}

#[test]
fn sessions_survive_handoff_and_wrap_in_workspace_catalog_over_bridge() {
    let (there, here) = (Host::new(), Host::new());
    let s1 = there.ok(&["projects", "session"]);
    let ws1 = field(&s1, "workspace").to_owned();
    let s2 = there.ok(&["projects", "session"]);
    let ws2 = field(&s2, "workspace").to_owned();
    there.ok(&["projects", "rename", &ws1, "Primary"]);

    // Live handoff preserves both sessions and their custom names.
    there.ok(&["handoff"]);
    let after = there.ok(&["projects", "list"]);
    assert!(after.contains(&ws1) && after.contains(r#""name":"Primary""#), "{after}");
    assert!(after.contains(&ws2) && after.contains(r#""name":"Session 2""#), "{after}");

    // Over a Bridge, legacy outer folds to one folder while workspaceCatalog carries both sessions.
    here.bridge_to(&there);
    let mut call = vec![56u8];
    call.extend(1u32.to_le_bytes());
    call.extend(4u32.to_le_bytes());
    call.extend(b"list");
    let raw = here.frame(&call).read();
    assert_eq!(raw[0], 18);
    let json = std::str::from_utf8(&raw[5..]).unwrap();
    let (_, nested) = json.split_once(r#","workspaceCatalog":"#).expect("expected workspaceCatalog");
    assert!(nested.contains(r#""sessions":true"#), "{nested}");
    assert!(nested.contains(&ws1) && nested.contains(&ws2), "{nested}");
    assert_eq!(nested.matches(r#""session":true"#).count(), 2, "{nested}");
}

#[test]
fn empty_and_missing_cwd_fall_back_and_base_home_mirrors_rename_and_restores() {
    let host = Host::new();
    let home = host.0.canonicalize().unwrap();
    let sub = host.0.join("Sub");
    std::fs::create_dir(&sub).unwrap();

    // Unnamed base `~` row mirrors primary terminal rename.
    let added = host.ok(&["projects", "add", "~"]);
    let base_id = field(&added, "id").to_owned();
    let opened = host.ok(&["projects", "open", &base_id, "--cwd", ""]);
    let t1 = integer(&opened, "terminal");
    host.ok(&["write", &t1.to_string(), "pwd\r"]);
    until(|| host.ok(&["read", &t1.to_string()]).contains(home.to_str().unwrap()));
    host.ok(&["rename", &t1.to_string(), "Main shell"]);
    assert!(host.ok(&["projects", "list"]).contains(r#""name":"Main shell""#));

    // Empty `--cwd ""` on `session` and missing `--cwd` on `share` fall back cleanly.
    let s2 = host.ok(&["projects", "session", "--cwd", ""]);
    let t2 = integer(&s2, "terminal");
    host.ok(&["write", &t2.to_string(), "pwd\r"]);
    until(|| host.ok(&["read", &t2.to_string()]).contains(home.to_str().unwrap()));
    let shared = host.ok(&["projects", "share", &base_id, "Shared", "--cwd", "/nonexistent/moonship-dir"]);
    let t3 = integer(&shared, "terminal");
    host.ok(&["write", &t3.to_string(), "pwd\r"]);
    until(|| host.ok(&["read", &t3.to_string()]).contains(home.to_str().unwrap()));

    // Reboot Restore preserves Session name and live cwd.
    host.ok(&["write", &t1.to_string(), &format!("cd '{}' && pwd\r", sub.display())]);
    until(|| host.ok(&["read", &t1.to_string()]).contains(sub.to_str().unwrap()));
    host.ok(&["shutdown"]);
    host.ok(&["restore"]);
    let restored = host.ok(&["projects", "list"]);
    assert!(restored.contains(&base_id) && restored.contains(r#""name":"Main shell""#), "{restored}");
    host.ok(&["write", "1", "pwd\r"]);
    until(|| host.ok(&["read", "1"]).contains(sub.to_str().unwrap()));
}
