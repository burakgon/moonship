use super::*;

#[test]
fn shared_folder_older_bridge_clients_receive_one_folder_and_all_of_its_terminals() {
    let (there, here) = (Host::new(), Host::new());
    let saved = there.ok(&["projects", "add", "~"]);
    let main = field(&saved, "id");
    here.bridge_to(&there);
    there.ok(&["projects", "open", main]);
    there.ok(&["projects", "share", main, "Review"]);
    let detailed = there.ok(&["projects", "list"]);
    let second = field(detailed.split_once(main).unwrap().1, "id");
    // One ordinary list call. Legacy decoders reject a repeated folder or
    // duplicate terminal ownership.
    let mut call = vec![56];
    call.extend(1u32.to_le_bytes());
    call.extend(4u32.to_le_bytes());
    call.extend(b"list");
    let raw = here.frame(&call).read();
    assert_eq!(raw[0], 18);
    let json = std::str::from_utf8(&raw[5..]).unwrap();
    let (legacy, nested) = json.split_once(r#","workspaceCatalog":"#).expect("missing separate catalog");
    // How its agents are set up goes with it, which a command does not print.
    let nested = nested.replace(r#""agentSetup":{"later":false,"profiles":[]},"#, "");
    assert_eq!(nested.strip_suffix('}'), Some(detailed.as_str()));
    assert_eq!(legacy.matches(r#""folder":"#).count(), 1);
    assert!(legacy.contains(r#""terminals":[1,2]"#));
    assert!(legacy.contains(main) && !legacy.contains(second));
    assert_eq!(here.ok(&["--on", "studio", "projects", "list"]), detailed);
    there.ok(&["close", "2"]);
    let updated = here.ok(&["--on", "studio", "projects", "forget", second]);
    assert_eq!(updated, there.ok(&["projects", "list"]));
    // The workspace it shared was started as a Terminal only, in the
    // project's folder: the project's own row says so from then on.
    assert_eq!(updated, saved.replace(r#""terminals":[],"issue":"""#, r#""terminals":[1],"issue":"","lastStart":{"profile":"","place":"folder"}"#));
}

#[test]
fn shared_folder_program_opens_in_the_chosen_workspace_or_nowhere() {
    fn string(frame: &mut Vec<u8>, value: &str) {
        frame.extend((value.len() as u32).to_le_bytes());
        frame.extend(value.as_bytes());
    }
    let (there, here) = (Host::new(), Host::new());
    let folder = there.0.join("Design notes");
    std::fs::create_dir(&folder).unwrap();
    here.bridge_to(&there);
    let first = there.ok(&["projects", "add", folder.to_str().unwrap()]);
    let id = field(&first, "id");
    there.ok(&["projects", "share", id, "Review"]);
    let saved = there.ok(&["projects", "list"]);
    let review = field(saved.split_once(id).unwrap().1, "id");
    let launch = |workspace: &str, cwd: &str| {
        let mut frame = vec![58];
        string(&mut frame, workspace);
        frame.extend(3u32.to_le_bytes());
        for arg in ["/bin/sh", "-c", r#"test "$PWD" = "$HOME/Design notes" && echo chosen-folder; exec cat"#] {
            string(&mut frame, arg);
        }
        string(&mut frame, cwd);
        frame.extend(1u32.to_le_bytes());
        string(&mut frame, "HOME=/not-the-host");
        here.frame(&frame).read()
    };
    let cwd = folder.to_str().unwrap();
    for (workspace, path) in [(review, there.0.to_str().unwrap()), (review, ""), ("stale", cwd)] {
        assert_eq!(launch(workspace, path)[0], 4);
    }
    assert_eq!(there.ok(&["projects", "list"]), saved);
    assert_eq!(launch(review, cwd), [1, 2, 0, 0, 0]);
    until(|| there.ok(&["read", "2"]).contains("chosen-folder"));
    let now = there.ok(&["projects", "list"]);
    assert!(now.split_once(review).unwrap().1.contains(r#""terminals":[1,2]"#), "{now}");
    assert!(!there.ok(&["layout"]).contains("helper"));
    std::fs::rename(&folder, there.0.join("Moved")).unwrap();
    assert_eq!(launch(review, cwd)[0], 4);
}

#[test]
fn bridge_projects_are_scoped_to_the_selected_computer_even_when_numbers_and_names_match() {
    let (there, here) = (Host::new(), Host::new());
    let local = here.0.join("Orbit");
    let remote = there.0.join("Orbit");
    std::fs::create_dir(&local).unwrap();
    std::fs::create_dir(&remote).unwrap();
    here.bridge_to(&there);
    let first = here.ok(&["projects", "add", local.to_str().unwrap()]);
    let second = here.ok(&["--on", "studio", "projects", "add", remote.to_str().unwrap()]);
    let id = field(&first, "id");
    let other = field(&second, "id");
    assert_ne!(id, other);
    assert!(!here.run(&["--on", "studio", "projects", "open", id]).status.success());
    assert_eq!(here.ok(&["--on", "studio", "projects", "list"]), second);
    let opened = here.ok(&["--on", "studio", "projects", "open", other]);
    assert_eq!(opened, here.ok(&["projects", "open", id]));
    assert_eq!(here.ok(&["--on", "studio", "projects", "list"]), there.ok(&["projects", "list"]));
    here.ok(&["bridge", "disconnect", "studio"]);
    assert_eq!(here.ok(&["projects", "list"]), first.replace("terminals\":[]", "terminals\":[1]"));
    assert_eq!(there.ok(&["projects", "list"]), second.replace("terminals\":[]", "terminals\":[1]"));
}

#[test]
fn a_bridge_expands_tilde_using_the_host_home_even_before_its_first_shell() {
    let (there, here) = (Host::new(), Host::new());
    let folder = there.0.join("Workspace α");
    std::fs::create_dir(&folder).unwrap();
    here.bridge_to(&there);
    let card = here.ok(&["--on", "studio", "projects", "add", "~/Workspace α"]);
    assert_eq!(field(&card, "folder"), folder.to_str().unwrap());
    let both = here.ok(&["--on", "studio", "projects", "add", "~"]);
    assert_eq!(here.ok(&["--on", "studio", "projects", "add", "~/"]), both);
    assert!(both.contains(&format!(r#""folder":"{}""#, there.0.display())));
    assert!(!both.contains(here.0.to_str().unwrap()));
    assert!(!here.run(&["--on", "studio", "projects", "add", "~other"]).status.success());
    assert!(!there.ok(&["layout"]).contains("tab "));
}

#[test]
fn splitting_a_pane_on_another_computer_uses_the_saved_workspace_after_cd() {
    let (there, here) = (Host::new(), Host::new());
    let folder = there.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    std::fs::create_dir(there.0.join("Elsewhere")).unwrap();
    here.bridge_to(&there);
    let card = there.ok(&["projects", "add", folder.to_str().unwrap()]);
    there.ok(&["projects", "open", field(&card, "id")]);
    there.ok(&["write", "1", "cd ../Elsewhere && pwd\r"]);
    until(|| there.ok(&["read", "1"]).contains(there.0.join("Elsewhere").to_str().unwrap()));
    // Beside, Terminal 1, right side, host shell, empty cwd and environment.
    assert_eq!(here.client(27, &[1, 1, 0, 0, 0]).read(), [1, 2, 0, 0, 0]);
    assert_eq!(there.ok(&["projects", "list"]), card.replace("terminals\":[]", "terminals\":[1,2]"));
    there.ok(&["write", "2", "pwd\r"]);
    until(|| there.ok(&["read", "2"]).contains(folder.to_str().unwrap()));
}

/// Four more than a side's number opens a Pane there and looks at nothing:
/// what was in front stays. No number above those is a side.
#[test]
fn a_pane_opened_beside_another_can_leave_the_front_where_it_is() {
    let (there, here) = (Host::new(), Host::new());
    here.bridge_to(&there);
    assert_eq!(there.ok(&["open", "--", "cat"]), "1");
    assert_eq!(there.ok(&["open", "--", "cat"]), "2");
    there.ok(&["focus", "2"]);
    assert_eq!(here.client(27, &[1, 5, 0, 0, 0]).read(), [1, 3, 0, 0, 0]);
    assert_eq!(there.ok(&["layout"]), "split row(1:1,3:1)\ntab 2\nfocus 2");
    assert_eq!(here.client(27, &[1, 1, 0, 0, 0]).read(), [1, 4, 0, 0, 0]);
    assert_eq!(there.ok(&["layout"]), "split row(1:1,4:1,3:2)\ntab 2\nfocus 4");
    let refused = here.client(27, &[1, 8, 0, 0, 0]).read();
    assert!(String::from_utf8_lossy(&refused).ends_with("no terminal 1, or no such side"), "{refused:?}");
}

/// No update is taken on while the list cannot be read (ADR-0092), so it is a
/// crash after which the next Core goes on without it.
#[test]
fn a_shell_can_still_split_where_a_core_began_without_its_projects() {
    let (there, here) = (Host::new(), Host::new());
    let saved = there.ok(&["projects", "add", "~"]);
    there.ok(&["projects", "open", field(&saved, "id")]);
    here.bridge_to(&there);
    let path = there.0.join("state/restore.projects");
    let backup = there.0.join("original");
    std::fs::rename(&path, &backup).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert!(there.fails(&["handoff"]).contains("state/restore.projects"));
    let core = || std::fs::read_to_string(there.0.join("r/core.pid")).unwrap();
    let before = core();
    assert!(Command::new("kill").args(["-9", before.trim()]).status().unwrap().success());
    until(|| core() != before);
    assert!(there.fails(&["projects", "list"]).contains("Cannot read Projects"));
    assert_eq!(here.client(27, &[1, 1, 0, 0, 0]).read(), [1, 2, 0, 0, 0]);
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(backup, path).unwrap();
    there.ok(&["handoff"]);
    assert_eq!(there.ok(&["projects", "list"]), saved.replace("terminals\":[]", "terminals\":[1,2]"));
}

#[test]
fn a_bridge_follower_learns_about_changes_elsewhere_and_no_name_a_person_gave() {
    let (there, here) = (Host::new(), Host::new());
    here.bridge_to(&there);
    let mut watcher = here.client(19, &[]);
    let first = watcher.projects_revision();
    let folder = there.0.join("Private name");
    std::fs::create_dir(&folder).unwrap();
    let card = there.ok(&["projects", "add", folder.to_str().unwrap()]);
    let id = field(&card, "id");
    let news = watcher.read();
    // The project is told by its folder, with when its person last wrote
    // there and looked, and by nothing else.
    let told = sidebar_of(&news);
    assert_eq!(told.clock_end, 1 + 5 * 4 + 2 * 8 + 3 * 4 + 8);
    assert_eq!(told.wrote.iter().map(|one| (one.0, one.1.as_str())).collect::<Vec<_>>(), [(0, id), (2, folder.to_str().unwrap())]);
    assert_eq!(String::from_utf8_lossy(&news).matches("Private name").count(), 1);
    let added = revision_of(&news);
    assert_ne!(first, added);
    let now = || here.client(12, &[]).projects_revision();
    assert_eq!(now(), added);
    there.ok(&["projects", "list"]);
    assert_eq!(now(), added);
    there.ok(&["projects", "share", id, "Private title"]);
    let shared = now();
    assert_ne!(shared, added);
    assert!(!String::from_utf8_lossy(&here.client(12, &[]).read()).contains("Private title"));
    there.ok(&["close", "1"]);
    let closed = now();
    assert_ne!(closed, shared);
    there.ok(&["projects", "forget", id]);
    let forgotten = now();
    assert_ne!(forgotten, closed);
    until(|| watcher.projects_revision() == forgotten);
}

/// Since when the one agent of a computer is as it is, and the computer's
/// clock as it was told: the last of a Sidebar.
fn since_of(frame: &[u8]) -> Option<(u64, u64)> {
    let told = sidebar_of(frame);
    match told.since[..] {
        [(1, since)] => Some((since, told.clock)),
        _ => None,
    }
}

#[test]
fn a_follower_hears_since_when_an_agent_is_as_it_is_and_an_update_keeps_it() {
    let (there, here) = (Host::new(), Host::new());
    here.bridge_to(&there);
    let says = |status: &str| format!(r"printf '\033]7501;state={status}:app=test-agent\007'; read x; ");
    let script = format!("{}{}{}{}exec cat", says("working"), says("working"), says("blocked"), says("idle"));
    assert_eq!(there.ok(&["open", "--", "sh", "-c", &script]).trim(), "1");
    let mut watcher = here.client(19, &[]);
    let mut next = || loop {
        let frame = watcher.read();
        if let Some(since) = Some(&frame).filter(|frame| frame[0] == 13).and_then(|frame| since_of(frame)) {
            return since;
        }
    };
    let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let (began, clock) = next();
    assert!(began <= clock && clock <= now() && clock + 20 > now(), "{began} {clock}");
    std::thread::sleep(std::time::Duration::from_millis(2100));
    // That it still works is no news, and an update takes the time along.
    there.ok(&["write", "1", "\r"]);
    let asked = || since_of(&here.client(12, &[]).read());
    until(|| asked().is_some_and(|(since, clock)| since == began && clock >= began + 2));
    there.ok(&["handoff"]);
    until(|| asked().is_some_and(|(since, _)| since == began));
    // It asks: that is news, and so is its rest after that.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    there.ok(&["write", "1", "\r"]);
    until(|| asked().is_some_and(|(since, _)| since > began));
    let (asks, _) = asked().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1100));
    there.ok(&["write", "1", "\r"]);
    until(|| asked().is_some_and(|(since, _)| since > asks));
}

#[test]
fn listing_or_adding_a_saved_folder_again_does_not_trigger_another_refresh() {
    let (there, here) = (Host::new(), Host::new());
    here.bridge_to(&there);
    let added = there.ok(&["projects", "add", "~"]);
    let revision = || here.client(12, &[]).projects_revision();
    let initial = revision();
    assert_eq!(there.ok(&["projects", "list"]), added);
    assert_eq!(there.ok(&["projects", "add", "~"]), added);
    assert_eq!(revision(), initial);
}

#[test]
fn a_sidebar_follower_hears_a_branch_switch_while_the_same_workspace_stays_open() {
    let (there, here) = (Host::new(), Host::new());
    let folder = there.repo();
    let saved = there.ok(&["projects", "add", folder.to_str().unwrap()]);
    there.ok(&["projects", "open", field(&saved, "id")]);
    here.bridge_to(&there);
    let mut follower = here.client(19, &[]);
    let mut revision = follower.projects_revision();
    for name in ["tools/verify", "next", "return"] {
        git(&folder, &["switch", "-c", name]);
        revision = follower.next_revision(revision);
        let list = here.ok(&["--on", "studio", "projects", "list"]);
        assert_eq!(field(&list, "branch"), name);
        assert_eq!(field(&list, "id"), field(&saved, "id"));
        assert!(list.contains(r#""terminals":[1]"#));
    }
    there.ok(&["write", "1", "git -c core.hooksPath=/dev/null switch -c in-terminal\r"]);
    follower.next_revision(revision);
    assert_eq!(field(&here.ok(&["--on", "studio", "projects", "list"]), "branch"), "in-terminal");
}

/// Goes to the branch `read`: the number that `follower` is told of it. The
/// branch was read by then. A first look at it that a busy computer makes
/// late takes any HEAD put there since the list was told for news, also one
/// of the same branch, as it cannot know better.
fn once_read(folder: &std::path::Path, follower: &mut Client) -> u64 {
    git(folder, &["switch", "-c", "read"]);
    follower.projects_revision()
}

#[test]
fn opening_another_sidebar_or_refreshing_the_git_index_keeps_the_same_revision() {
    let (there, here) = (Host::new(), Host::new());
    let folder = there.repo();
    there.ok(&["projects", "add", folder.to_str().unwrap()]);
    here.bridge_to(&there);
    let before = here.client(12, &[]).projects_revision();
    let mut first = here.client(19, &[]);
    assert_eq!(first.projects_revision(), before);
    let mut second = here.client(19, &[]);
    assert_eq!(second.projects_revision(), before);
    let read = once_read(&folder, &mut first);
    assert_ne!(read, before);
    let before = read;
    assert_eq!(second.projects_revision(), before);
    git(&folder, &["status", "--porcelain"]);
    git(&folder, &["update-index", "--refresh"]);
    git(&folder, &["symbolic-ref", "HEAD", "refs/heads/read"]);
    assert_eq!(here.client(12, &[]).projects_revision(), before);
    git(&folder, &["switch", "-c", "together"]);
    let changed = first.projects_revision();
    assert_ne!(changed, before);
    assert_eq!(second.projects_revision(), changed);
    assert_eq!(here.client(12, &[]).projects_revision(), changed);
}

#[test]
fn a_saved_folder_opened_as_a_linked_worktree_follows_its_private_head_through_handoff_and_close() {
    let (there, here) = (Host::new(), Host::new());
    let main = there.repo();
    let linked = there.0.join("Parallel");
    std::fs::create_dir(&linked).unwrap();
    let row = there.ok(&["projects", "add", linked.to_str().unwrap()]);
    here.bridge_to(&there);
    let mut follower = here.client(19, &[]);
    let first = follower.projects_revision();
    git(&main, &["worktree", "add", "-b", "parallel", linked.to_str().unwrap()]);
    there.ok(&["projects", "open", field(&row, "id")]);
    let opened = follower.next_revision(first);
    git(&linked, &["switch", "-c", "tasks/linked"]);
    let switched = follower.next_revision(opened);
    let list = || here.ok(&["--on", "studio", "projects", "list"]);
    until(|| field(&list(), "branch") == "tasks/linked");
    assert_eq!(field(&list(), "root"), main.to_str().unwrap());
    there.ok(&["handoff"]);
    let restored = follower.next_revision(switched);
    git(&linked, &["switch", "--detach"]);
    follower.next_revision(restored);
    until(|| field(&list(), "branch").is_empty());
    there.ok(&["close", "1"]);
    let closed = follower.projects_revision();
    git(&linked, &["switch", "parallel"]);
    follower.next_revision(closed);
    until(|| field(&list(), "branch") == "parallel");
    assert_eq!(std::fs::read_to_string(main.join(".git/HEAD")).unwrap(), "ref: refs/heads/main\n");
}

#[test]
fn a_burst_of_atomic_head_replacements_cannot_drop_the_next_switch() {
    let (there, here) = (Host::new(), Host::new());
    let folder = there.repo();
    there.ok(&["projects", "add", folder.to_str().unwrap()]);
    here.bridge_to(&there);
    let mut follower = here.client(19, &[]);
    let first = follower.projects_revision();
    let before = once_read(&folder, &mut follower);
    assert_ne!(before, first);
    let head = folder.join(".git/HEAD");
    let lock = folder.join(".git/HEAD.lock");
    for _ in 0..512 {
        std::fs::write(&lock, "ref: refs/heads/read\n").unwrap();
        std::fs::rename(&lock, &head).unwrap();
    }
    assert_eq!(here.client(12, &[]).projects_revision(), before);
    git(&folder, &["switch", "-c", "after-the-burst"]);
    follower.next_revision(before);
    assert_eq!(field(&there.ok(&["projects", "list"]), "branch"), "after-the-burst");
}
