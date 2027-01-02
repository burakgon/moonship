use super::*;

/// The id of the workspace with this name.
fn named<'a>(list: &'a str, name: &str) -> &'a str {
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#)));
    row.unwrap_or_else(|| panic!("no {name}: {list}")).split('"').next().unwrap()
}

/// 0.15 reads the catalog itself and knows nothing of the file beside it.
/// What it changes there must not cost a name or a workspace.
#[test]
fn names_and_shared_workspaces_are_kept_beside_the_catalog_earlier_versions_read() {
    let host = Host::new();
    let repo = host.repo();
    let main = field(&host.ok(&["projects", "add", repo.to_str().unwrap()]), "id").to_owned();
    host.ok(&["projects", "create", &main, "Sidebar review"]);
    host.ok(&["projects", "share", &main, "Reading list"]);
    let before = host.ok(&["projects", "list"]);
    let reading = named(&before, "Reading list").to_owned();

    let catalog = host.0.join("state/restore.projects");
    let beside = host.0.join("state/restore.projects.names");
    let bytes = std::fs::read(&catalog).unwrap();
    let has = |text: &str| bytes.windows(text.len()).any(|w| w == text.as_bytes());
    assert_eq!((bytes[4], &bytes[5..9]), (1, &2u32.to_le_bytes()[..]), "two folders, as version one has them");
    assert!(has("sidebar-review") && !has("Sidebar review") && !has("Reading list") && !has(&reading));

    // Without that file, and the copy that would be taken in its place, this is
    // what an earlier version sees and changes.
    let away = host.0.join("state/away");
    // A Core that runs writes again what is gone under it.
    host.next_core_finds(|| {
        std::fs::rename(&beside, &away).unwrap();
        std::fs::remove_file(beside.with_extension("names.flushed")).unwrap();
    });
    let old = host.ok(&["projects", "list"]);
    assert_eq!(old.matches(r#""folder":"#).count(), 2, "{old}");
    assert!(old.contains(r#""name":"ms/sidebar-review""#) && !old.contains("Reading list"), "{old}");
    let review = named(&old, "ms/sidebar-review").to_owned();
    let added = host.0.join("Atlas");
    std::fs::create_dir(&added).unwrap();
    host.ok(&["projects", "add", added.to_str().unwrap()]);
    assert!(!beside.exists(), "nothing to keep there");

    host.next_core_finds(|| std::fs::rename(&away, &beside).unwrap());
    let after = host.ok(&["projects", "list"]);
    assert_eq!((named(&after, "Sidebar review"), named(&after, "Reading list")), (&*review, &*reading));
    assert!(after.contains(r#""project":"Atlas""#), "{after}");
    assert_eq!(after.matches(r#""id":"#).count(), before.matches(r#""id":"#).count() + 1);

    // A workspace it forgot takes its name along, whatever the file says.
    host.ok(&["close", "1"]);
    let stale = std::fs::read(&beside).unwrap();
    host.ok(&["projects", "forget", &review]);
    assert_ne!(std::fs::read(&beside).unwrap(), stale);
    std::fs::write(&beside, stale).unwrap();
    host.ok(&["handoff"]);
    let last = host.ok(&["projects", "list"]);
    assert!(!last.contains("idebar") && last.contains("Reading list"), "{last}");
}

/// The window stays open while an update replaces the Core behind it.
#[test]
fn a_window_from_before_an_update_sees_each_folder_once_with_all_its_terminals() {
    let host = Host::new();
    let folder = host.0.join("Studio");
    std::fs::create_dir(&folder).unwrap();
    let main = field(&host.ok(&["projects", "add", folder.to_str().unwrap()]), "id").to_owned();
    host.ok(&["projects", "open", &main]);
    host.ok(&["projects", "share", &main, "Reading list"]);
    let count = |reply: &[u8], text: &str| reply.windows(text.len()).filter(|w| *w == text.as_bytes()).count();
    let old = host.core(&["list"]);
    assert_eq!((old[0], &old[1..5]), (25, &1u32.to_le_bytes()[..]), "{old:?}");
    assert_eq!((count(&old, folder.to_str().unwrap()), count(&old, "Reading list")), (1, 0));
    let ids = [2u32, 1, 2].map(u32::to_le_bytes).concat();
    assert!(old.windows(ids.len()).any(|w| w == ids), "both Terminals: {old:?}");
    let new = host.core(&["with-titles", "list"]);
    assert_eq!((count(&new, folder.to_str().unwrap()), count(&new, "Reading list")), (2, 1));
}

#[test]
fn a_write_that_fails_halfway_leaves_every_workspace_its_name() {
    let host = Host::new();
    let repo = host.repo();
    let main = field(&host.ok(&["projects", "add", repo.to_str().unwrap()]), "id").to_owned();
    host.ok(&["projects", "create", &main, "Sidebar review"]);
    host.ok(&["close", "1"]);
    let list = host.ok(&["projects", "list"]);
    let review = named(&list, "Sidebar review");
    // A folder in the place where a new file is first written.
    let fails = |file: &str, args: &[&str]| {
        let blocked = host.0.join(format!("state/{file}.partial"));
        std::fs::create_dir(&blocked).unwrap();
        assert!(host.fails(args).contains("save"), "{args:?}");
        std::fs::remove_dir(&blocked).unwrap();
        // The next Core knows only what the files say.
        host.ok(&["handoff"]);
        host.ok(&["projects", "list"])
    };
    assert_eq!(fails("restore.projects", &["projects", "forget", review]), list);
    assert_eq!(fails("restore.projects.names", &["projects", "share", &main, "Reading list"]), list);
    host.ok(&["projects", "share", &main, "Reading list"]);
    host.ok(&["close", "2"]);
    let gone = fails("restore.projects.names", &["projects", "forget", review]);
    assert!(!gone.contains(review) && gone.contains(&main), "{gone}");
    // Without any name left there is no file, which needs no room.
    let reading = named(&gone, "Reading list").to_owned();
    host.ok(&["projects", "forget", &reading]);
    assert!(["", ".flushed"].iter().all(|copy| !host.0.join(format!("state/restore.projects.names{copy}")).exists()));
    host.ok(&["handoff"]);
    let last = host.ok(&["projects", "list"]);
    assert!(last.contains(&main) && !last.contains("Reading list") && !last.contains(review), "{last}");
}

#[test]
fn shared_folder_keeps_titles_and_terminal_owners_through_close_and_handoff() {
    let host = Host::new();
    let folder = host.0.join("Studio");
    std::fs::create_dir(&folder).unwrap();
    let before = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let main = field(&before, "id");
    host.ok(&["projects", "open", main]);
    let second = host.ok(&["projects", "share", main, "Notları gözden geçir"]);
    assert_eq!(integer(&second, "terminal"), 2);
    let listing = host.ok(&["projects", "list"]);
    let saved = listing.split_once(main).unwrap().1;
    let id = field(saved, "id");
    assert_ne!(id, main);
    assert!(listing.contains(r#""sharedWorkspaces":true"#), "{listing}");
    assert_eq!(listing.matches(r#""shared":true"#).count(), 2, "{listing}");
    assert!(saved.contains(r#""name":"Notları gözden geçir""#), "{listing}");
    assert!(saved.contains(r#""terminals":[1]"#) && saved.contains(r#""terminals":[2]"#), "{listing}");
    assert_eq!(listing.matches(r#""project":"Studio""#).count(), 2);
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), listing);
    host.ok(&["close", "2"]);
    host.ok(&["projects", "open", id]);
    let reopened = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    assert_eq!(reopened.matches(r#""project":"Studio""#).count(), 2);
    let work = reopened.split_once(id).unwrap().1;
    assert!(work.contains(r#""terminals":[3]"#), "{work}");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    host.ok(&["close", "3"]);
    host.ok(&["projects", "forget", id]);
    let remaining = host.ok(&["projects", "list"]);
    assert!(remaining.contains(main) && !remaining.contains(id) && !remaining.contains(r#""shared":true"#));
}

#[test]
fn a_detached_checkout_can_start_a_workspace_but_a_plain_folder_cannot() {
    let host = Host::new();
    let repo = host.repo();
    git(&repo, &["switch", "--detach", "HEAD"]);
    let checkout = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    assert!(checkout.contains(r#""git":true"#) && field(&checkout, "branch").is_empty(), "{checkout}");
    let direct = host.ok(&["projects", "bases", field(&checkout, "id")]);
    assert!(!field(&direct, "key").is_empty(), "{direct}");
    let notes = host.0.join("Notes");
    std::fs::create_dir(&notes).unwrap();
    std::fs::create_dir(notes.join(".git")).unwrap();
    let all = host.ok(&["projects", "add", notes.to_str().unwrap()]);
    assert_eq!(all.matches(r#""git":false"#).count(), 1, "{all}");
    let plain = field(all.split_once(field(&checkout, "id")).unwrap().1, "id");
    let reason = host.fails(&["projects", "create", plain, "New notes"]);
    assert!(reason.contains("Git checkout"), "{reason}");
    assert_eq!(host.ok(&["layout"]), "");
    assert!(!host.0.join("Moonship Workspaces").exists());
}

#[test]
fn a_missing_saved_workspace_does_not_let_create_reuse_its_location_or_leave_an_orphan_branch() {
    let host = Host::new();
    let (repo, source) = host.saved_repo();
    let preview = host.ok(&["projects", "bases", &source]);
    let destination = PathBuf::from(field(&preview, "destination")).join("cleanup");
    std::fs::create_dir_all(&destination).unwrap();
    host.ok(&["projects", "add", destination.to_str().unwrap()]);
    std::fs::rename(&destination, host.0.join("Archived")).unwrap();
    let saved = host.ok(&["projects", "list"]);
    let reason = host.fails(&["projects", "create", &source, "Cleanup"]);
    assert!(!destination.exists(), "{reason}");
    assert!(reason.contains("another name"), "{reason}");
    assert_eq!(host.ok(&["projects", "list"]), saved);
    assert_eq!(host.ok(&["layout"]), "");
    assert!(!repo.join(".git/refs/heads/ms/cleanup").exists());
}

#[test]
fn previewing_a_closed_workspace_reads_git_bases_on_its_own_computer_without_opening_a_tab() {
    let host = Host::new();
    let repo = host.repo();
    git(&repo, &["branch", "release"]);
    host.install("bin/codex", "#!/bin/sh\nexit 31\n");
    let saved = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    let source = field(&saved, "id");
    let choices = host.ok(&["projects", "bases", source]);
    assert_eq!(field(&choices, "name"), "Orbit");
    assert!(choices.contains(r#""name":"main""#), "{choices}");
    assert!(choices.contains(r#""name":"release""#));
    assert!(choices.contains(r#""agents":["codex"]"#));
    let key = field(&choices, "key");
    assert!(key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()));
    let client = Host::new();
    client.bridge_to(&host);
    assert_eq!(client.ok(&["--on", "studio", "projects", "bases", source]), choices);
    assert!(!client.ok(&["layout"]).contains("tab "));
    assert!(!host.ok(&["layout"]).contains("tab "));
    assert!(!host.0.join("Moonship Workspaces").exists());
    assert_eq!(host.ok(&["projects", "list"]), saved);
}

#[test]
fn create_checks_each_explicit_choice_before_git_makes_a_branch_or_worktree() {
    let host = Host::new();
    let (repo, source) = host.saved_repo();
    let preview = host.ok(&["projects", "bases", &source]);
    let stale = field(&preview, "key");
    git(&repo, &["commit", "-qm", "Move the branch", "--allow-empty"]);
    let saved = host.ok(&["projects", "list"]);
    for (flags, reason) in [
        (&["--base", stale][..], "changed"),
        (&["--agent", "missing"], "agent"),
        (&["--agent", "codex", "--agent", "pi"], "projects create"),
        (&["--link", "team/Orbit#5"], "projects create"),
        (&["--base", "abc"], "starting point"),
    ] {
        let mut args = vec!["projects", "create", &source, "Release notes"];
        args.extend_from_slice(flags);
        let error = host.fails(&args);
        assert!(error.contains(reason), "{args:?} {error}");
        assert_eq!(host.ok(&["projects", "list"]), saved);
        assert_eq!(host.ok(&["layout"]), "");
        assert!(!host.0.join("Moonship Workspaces").exists());
        assert!(!repo.join(".git/refs/heads/ms/release-notes").exists());
    }
}

#[test]
fn a_remote_task_starts_an_isolated_worktree_from_the_selected_base_and_leaves_the_folder_alone() {
    let (here, there) = (Host::new(), Host::new());
    let (source, id) = there.saved_repo();
    git(&source, &["switch", "-qc", "release"]);
    std::fs::write(source.join("notes"), "committed").unwrap();
    git(&source, &["add", "notes"]);
    git(&source, &["commit", "-qm", "Release notes"]);
    git(&source, &["switch", "-q", "main"]);
    std::fs::write(source.join("draft"), "private").unwrap();
    there.install("bin/codex", "#!/bin/sh\npwd >\"$HOME/program\"\nexec /bin/cat\n");
    here.bridge_to(&there);
    let choices = here.ok(&["--on", "studio", "projects", "bases", &id]);
    let base = choices.split_once(r#""name":"release""#).unwrap().0.rsplit_once(r#""key":""#).unwrap().1;
    let key = base.split_once('"').unwrap().0;
    let result = here.ok(&["--on", "studio", "projects", "create", &id, "Release notes", "--base", key,
        "--agent", "codex"]);
    assert_eq!(integer(&result, "terminal"), 1);
    let created = PathBuf::from(field(&choices, "destination")).join("release-notes");
    until(|| std::fs::read_to_string(there.0.join("program")).is_ok_and(|dir| dir.trim() == created.to_str().unwrap()));
    assert_eq!(std::fs::read_to_string(created.join("notes")).unwrap(), "committed");
    assert!(!created.join("draft").exists());
    assert_eq!(std::fs::read_to_string(source.join("draft")).unwrap(), "private");
    let projects = there.ok(&["projects", "list"]);
    assert!(projects.contains(r#""name":"Release notes""#), "{projects}");
    assert!(projects.contains(r#""branch":"main","stage":"doing","terminals":[]"#), "{projects}");
    assert!(projects.contains(r#""branch":"ms/release-notes","stage":"doing","terminals":[1]"#), "{projects}");
    assert!(!here.0.join("Moonship Workspaces").exists());
    assert!(!here.ok(&["layout"]).contains("tab "));
}

#[test]
fn shared_folder_rejects_ambiguous_titles_and_resolves_ids_on_the_right_computer() {
    let (here, there) = (Host::new(), Host::new());
    let folder = there.0.join("Notes");
    std::fs::create_dir(&folder).unwrap();
    git(&folder, &["init", "--quiet", "-b", "main"]);
    let main = there.ok(&["projects", "add", folder.to_str().unwrap()]);
    let id = field(&main, "id");
    here.bridge_to(&there);
    assert_eq!(
        here.ok(&["--on", "studio", "projects", "share", id, "First draft"]),
        r#"{"version":1,"terminal":1}"#
    );
    let listing = there.ok(&["projects", "list"]);
    assert_eq!(listing, here.ok(&["--on", "studio", "projects", "list"]));
    assert!(listing.contains(r#""name":"First draft""#));
    for title in ["", " \t ", "  First Draft ", "notes", "main", "a\nb", "a\u{202e}b", &"z".repeat(513)] {
        there.fails(&["projects", "share", id, title]);
        assert_eq!(there.ok(&["projects", "list"]), listing);
    }
    assert!(!here.ok(&["projects", "list"]).contains(id));
    assert_eq!(here.ok(&["layout"]), "");
    assert!(!folder.join(".git/refs/heads/main").exists());
    assert!(!there.0.join("Moonship Workspaces").exists());
}

#[test]
fn a_shared_workspace_starts_with_an_agent_of_its_computer_or_is_not_made() {
    let (here, there) = (Host::new(), Host::new());
    let folder = there.0.join("Notes");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("plan"), "Draft of the plan").unwrap();
    let main = there.ok(&["projects", "add", folder.to_str().unwrap()]);
    let id = field(&main, "id");
    here.bridge_to(&there);
    there.install(".local/bin/codex", "#!/bin/sh\necho \"Codex reads: $(cat plan)\"\nexec cat\n");
    here.install(".local/bin/pi", "#!/bin/sh\nexec cat\n");
    let before = there.ok(&["projects", "list"]);
    for options in [
        &["--agent"][..], &["--agent", ""], &["--agent", "pi"], &["--agent", "sh"], &["--agent", "/bin/sh"],
        &["codex", "/bin/sh"], &["--base", "codex"], &["--agent", "codex", "--base"],
    ] {
        let args = [&["--on", "studio", "projects", "share", id, "Plan review"], options].concat();
        here.fails(&args);
        there.fails(&args[2..]);
        assert_eq!(there.ok(&["projects", "list"]), before, "{options:?}");
    }
    // The program its worker found must be the one the Core finds.
    for agent in [["codex", "/bin/sh"], ["pi", "/bin/sh"], ["--agent", "codex"]] {
        assert_eq!(there.core(&[&["share", id, "Plan review"][..], &agent].concat())[0], 4, "{agent:?}");
        assert_eq!(there.ok(&["projects", "list"]), before, "{agent:?}");
    }
    assert_eq!(
        here.ok(&["--on", "studio", "projects", "share", id, "Plan review", "--agent", "codex"]),
        r#"{"version":1,"terminal":1}"#
    );
    until(|| there.ok(&["read", "1"]).contains("Codex reads: Draft of the plan"));
    let listing = there.ok(&["projects", "list"]);
    let (_, review) = listing.split_once(r#""name":"Plan review""#).unwrap();
    assert!(review.contains(r#""terminals":[1]"#), "{listing}");
}

#[test]
fn a_new_computer_starts_with_no_projects() {
    let host = Host::new();
    assert_eq!(host.ok(&["projects", "list"]), r#"{"version":1,"workspaces":[],"bots":[],"agents":[],"sharedWorkspaces":true,"workspaceTasks":true,"taskAgents":[],"chatAgents":[],"setups":true,"agentModels":true,"uploads":true,"startKeys":true,"conversations":true,"profiles":[],"profileProblems":[],"agentVersions":true,"profileSetup":true,"profileCarry":true,"profileSignIn":true,"agentUpdates":true,"moonshipUpdates":true,"mcpServers":true,"lastStart":{"place":"folder","always":""},"actions":true,"pullRequests":true,"begin":1,"abreast":1,"making":1,"turns":2,"ports":true,"projectRepositories":true,"tempProjects":true,"temps":[]}"#);
    assert!(!host.ok(&["layout"]).contains("tab "));
}

#[test]
fn adding_a_plain_folder_remembers_one_workspace_across_restarts_without_launching_a_program() {
    let host = Host::new();
    let folder = host.0.join("İş planı");
    std::fs::create_dir(&folder).unwrap();
    let alias = host.0.join("alias");
    std::os::unix::fs::symlink(&folder, &alias).unwrap();
    let added = host.ok(&["projects", "add", alias.to_str().unwrap()]);
    let id = field(&added, "id");
    assert!(!id.is_empty());
    assert_eq!(
        added,
        format!(
            r#"{{"version":1,"workspaces":[{{"id":"{id}","project":"İş planı","root":"{0}","name":"İş planı","folder":"{0}","git":false,"branch":"","stage":"doing","terminals":[],"issue":""}}],"bots":[],"agents":[],"sharedWorkspaces":true,"workspaceTasks":true,"taskAgents":[],"chatAgents":[],"setups":true,"agentModels":true,"uploads":true,"startKeys":true,"conversations":true,"profiles":[],"profileProblems":[],"agentVersions":true,"profileSetup":true,"profileCarry":true,"profileSignIn":true,"agentUpdates":true,"moonshipUpdates":true,"mcpServers":true,"lastStart":{{"place":"folder","always":""}},"actions":true,"pullRequests":true,"begin":1,"abreast":1,"making":1,"turns":2,"ports":true,"projectRepositories":true,"tempProjects":true,"temps":[]}}"#,
            folder.display()
        )
    );
    assert!(!host.ok(&["layout"]).contains("tab "));
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "list"]), added);
    assert_eq!(host.ok(&["projects", "add", folder.to_str().unwrap()]), added);
}

#[test]
fn opening_a_saved_workspace_creates_a_shell_there_and_closing_keeps_the_card() {
    let host = Host::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    let added = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let id = field(&added, "id");
    assert_eq!(host.ok(&["projects", "open", id]), r#"{"version":1,"terminal":1}"#);
    host.ok(&["write", "1", "pwd\r"]);
    until(|| host.ok(&["read", "1"]).contains(folder.to_str().unwrap()));
    assert_eq!(host.ok(&["projects", "list"]), added.replace("terminals\":[]", "terminals\":[1]"));
    host.ok(&["close", "1"]);
    assert_eq!(host.ok(&["projects", "list"]), added);
}

#[test]
fn closing_a_focused_tab_prefers_the_nearest_tab_in_its_workspace() {
    let host = Host::new();
    for name in ["Orbit", "Atlas", "Notes"] {
        std::fs::create_dir(host.0.join(name)).unwrap();
    }
    for name in ["Orbit", "Orbit", "Atlas", "Orbit", "Notes"] {
        let shell = host.command(&["open", "--", "cat"]).current_dir(host.0.join(name)).output().unwrap();
        assert!(shell.status.success());
    }
    host.ok(&["focus", "2"]);
    host.ok(&["close", "2"]);
    assert!(host.ok(&["layout"]).ends_with("focus 1"));
    // The only remaining Orbit tab is across an unrelated workspace.
    host.ok(&["close", "1"]);
    assert!(host.ok(&["layout"]).ends_with("focus 4"));
    // Without another Orbit tab the next row keeps its usual priority.
    host.ok(&["close", "4"]);
    assert!(host.ok(&["layout"]).ends_with("focus 5"));
}

#[test]
fn a_terminal_keeps_its_launch_workspace_after_cd_and_handoff_and_its_helpers_follow_it() {
    let host = Host::new();
    let root = host.0.join("First");
    let next = host.0.join("Second");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&next).unwrap();
    let launched = host.command(&["open", "--", "sh"]).current_dir(&root).output().unwrap();
    assert!(launched.status.success());
    host.ok(&["write", "1", "cd ../Second; pwd\r"]);
    until(|| host.ok(&["read", "1"]).contains(next.to_str().unwrap()));
    let helper = host.command(&["open", "--parent", "1", "--", "sh"]).current_dir(&next).output().unwrap();
    assert!(helper.status.success());
    let original = host.ok(&["projects", "list"]);
    assert_eq!(field(&original, "folder"), root.to_str().unwrap());
    assert!(!original.contains("Second"), "{original}");
    assert!(original.contains(r#""terminals":[1,2]"#), "{original}");
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), original);
    host.ok(&["close", "1"]);
    assert_eq!(host.ok(&["projects", "list"]), original.replace("[1,2]", "[2]"));
    host.ok(&["close", "2"]);
    assert_eq!(host.ok(&["projects", "list"]), original.replace("[1,2]", "[]"));
}

#[test]
fn forgetting_a_closed_card_retires_its_id_and_keeps_every_file() {
    let host = Host::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("story.txt"), "keep me").unwrap();
    let first = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let id = field(&first, "id");
    host.ok(&["projects", "open", id]);
    assert!(!host.run(&["projects", "forget", id]).status.success());
    host.ok(&["close", "1"]);
    assert_eq!(host.ok(&["projects", "forget", id]), r#"{"version":1,"workspaces":[],"bots":[],"agents":[],"sharedWorkspaces":true,"workspaceTasks":true,"taskAgents":[],"chatAgents":[],"setups":true,"agentModels":true,"uploads":true,"startKeys":true,"conversations":true,"profiles":[],"profileProblems":[],"agentVersions":true,"profileSetup":true,"profileCarry":true,"profileSignIn":true,"agentUpdates":true,"moonshipUpdates":true,"mcpServers":true,"lastStart":{"place":"folder","always":""},"actions":true,"pullRequests":true,"begin":1,"abreast":1,"making":1,"turns":2,"ports":true,"projectRepositories":true,"tempProjects":true,"temps":[]}"#);
    host.ok(&["shutdown"]);
    let next = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    assert_ne!(field(&next, "id"), id);
    assert!(!host.run(&["projects", "open", id]).status.success());
    assert_eq!(std::fs::read_to_string(folder.join("story.txt")).unwrap(), "keep me");
}

#[test]
fn nested_launches_group_at_the_checkout_and_linked_worktrees_share_a_project() {
    let host = Host::new();
    let main = host.repo();
    let other = host.0.join("Parallel");
    git(&main, &["worktree", "add", "-b", "tasks/verify", other.to_str().unwrap()]);
    let child = other.join("src");
    std::fs::create_dir(&child).unwrap();
    host.ok(&["projects", "add", main.to_str().unwrap()]);
    let launched = host.command(&["open", "--", "sh"]).current_dir(&child).output().unwrap();
    assert!(launched.status.success());
    let list = host.ok(&["projects", "list"]);
    assert_eq!(list.matches(r#""project":"Orbit""#).count(), 2, "{list}");
    assert_eq!(list.matches(&format!(r#""root":"{}""#, main.display())).count(), 2, "{list}");
    assert!(list.contains(r#""branch":"main""#), "{list}");
    assert!(
        list.contains(&format!(
            r#""name":"tasks/verify","folder":"{}","git":true,"branch":"tasks/verify","stage":"doing","terminals":[1]"#,
            other.display()
        )),
        "{list}"
    );
    assert_eq!(host.ok(&["projects", "add", other.to_str().unwrap()]), list);
    git(&other, &["switch", "-c", "renamed"]);
    assert_eq!(host.ok(&["projects", "list"]), list.replace("tasks/verify", "renamed"));
}

#[test]
fn restore_reopens_the_last_directory_without_reassigning_the_workspace() {
    let host = Host::new();
    let root = host.0.join("First");
    let next = host.0.join("Second");
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir(&next).unwrap();
    let added = host.ok(&["projects", "add", root.to_str().unwrap()]);
    host.ok(&["projects", "open", field(&added, "id")]);
    host.ok(&["write", "1", "cd ../Second; pwd\r"]);
    until(|| host.ok(&["read", "1"]).contains(next.to_str().unwrap()));
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["restore"]), "1");
    host.ok(&["write", "1", "pwd\r"]);
    until(|| host.ok(&["read", "1"]).contains(next.to_str().unwrap()));
    assert_eq!(host.ok(&["projects", "list"]), added.replace("terminals\":[]", "terminals\":[1]"));
}

#[test]
fn restoring_terminals_saved_before_projects_keeps_helpers_with_their_opener() {
    let host = Host::new();
    // Making Projects unavailable leaves Restore with a legacy layout
    // that has folders and Helper relationships but no workspace IDs.
    let barred = crate::barred::bar(&host.0.join("state/restore.projects"));
    let orbit = host.0.join("Orbit");
    let atlas = host.0.join("Atlas");
    std::fs::create_dir(&orbit).unwrap();
    std::fs::create_dir(&atlas).unwrap();
    assert!(host.command(&["open", "--", "cat"]).current_dir(&orbit).output().unwrap().status.success());
    assert!(
        host.command(&["open", "--parent", "1", "--", "cat"]).current_dir(&atlas).output().unwrap().status.success()
    );
    host.ok(&["shutdown"]);
    barred.open();
    host.ok(&["restore"]);
    let rows = host.ok(&["projects", "list"]);
    assert_eq!(rows.matches(r#""folder":"#).count(), 1, "{rows}");
    assert_eq!(field(&rows, "folder"), orbit.to_str().unwrap());
    assert!(rows.contains(r#""terminals":[1,2]"#));
    host.ok(&["write", "2", "pwd\r"]);
    until(|| host.ok(&["read", "2"]).contains(atlas.to_str().unwrap()));
}

#[test]
fn projects_help_lists_actions_and_side_effects_without_connecting() {
    let host = Host::new();
    let help = host.ok(&["projects", "help"]);
    for word in ["list", "add", "open", "share", "bases", "create", "delete", "forget"] {
        assert!(help.contains(&format!("\n  {word} ")), "missing {word} in {help}");
    }
    assert_eq!(host.ok(&["projects", "--help"]), help);
    assert!(!host.0.join("r/core.sock").exists());
}

#[test]
fn the_local_cli_can_add_the_current_folder_without_forwarding_it_to_a_bridge() {
    let (there, here) = (Host::new(), Host::new());
    let folder = here.0.join("Useful notes");
    std::fs::create_dir(&folder).unwrap();
    here.bridge_to(&there);
    let result = here.ok(&["projects", "add", "Useful notes"]);
    assert_eq!(field(&result, "folder"), folder.to_str().unwrap());
    let from_child = here.command(&["projects", "add", "."]).current_dir(&folder).output().unwrap();
    assert!(from_child.status.success());
    assert_eq!(String::from_utf8(from_child.stdout).unwrap().trim_end(), result);
    here.fails(&["--on", "studio", "projects", "add", "."]);
    assert!(!there.ok(&["projects", "list"]).contains(here.0.to_str().unwrap()));
}

#[test]
fn replacing_a_workspace_by_a_link_does_not_retarget_saved_actions_or_titles() {
    let host = Host::new();
    let (folder, id) = host.saved_repo();
    let saved = host.ok(&["projects", "list"]);
    let archived = host.0.join("Archived");
    std::fs::rename(&folder, &archived).unwrap();
    let other = host.repo();
    git(&other, &["switch", "-c", "do-not-follow"]);
    let moved = host.0.join("Other");
    std::fs::rename(other, &moved).unwrap();
    std::os::unix::fs::symlink(&moved, &folder).unwrap();
    let unavailable = host.ok(&["projects", "list"]);
    assert!(!unavailable.contains("do-not-follow"), "{unavailable}");
    assert_eq!(field(&unavailable, "id"), id);
    host.fails(&["projects", "open", &id]);
    host.fails(&["projects", "bases", &id]);
    assert_eq!(host.ok(&["layout"]), "");
    std::fs::remove_file(&folder).unwrap();
    std::fs::rename(archived, folder).unwrap();
    assert_eq!(host.ok(&["projects", "list"]), saved);
}

#[test]
fn plain_nested_folders_stay_independent_of_unrelated_git_markers() {
    let host = Host::new();
    let parent = host.0.join("Notes");
    let child = parent.join("Inbox");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::write(parent.join(".git"), "ordinary text").unwrap();
    let card = host.ok(&["projects", "add", child.to_str().unwrap()]);
    assert_eq!(field(&card, "folder"), child.to_str().unwrap());
    std::fs::remove_file(parent.join(".git")).unwrap();
    std::fs::create_dir(parent.join(".git")).unwrap();
    assert_eq!(host.ok(&["projects", "add", child.to_str().unwrap()]), card);
    git(&parent, &["init", "--quiet", "-b", "main"]);
    assert_eq!(host.ok(&["projects", "list"]), card);
    host.ok(&["projects", "open", field(&card, "id")]);
    assert_eq!(host.ok(&["projects", "list"]), card.replace("terminals\":[]", "terminals\":[1]"));
}

/// The power went as the very first list was written, which has no copy. It
/// locks nobody out: what is left is kept, and that is said once, where the
/// notifications are.
#[test]
fn a_list_that_a_power_cut_left_empty_is_begun_anew_and_that_is_said_once() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::new();
    let folder = host.0.join("orbit");
    std::fs::create_dir(&folder).unwrap();
    let state = host.0.join("state");
    let list = state.join("restore.projects");
    let left = |bytes: &[u8]| {
        host.ok(&["shutdown"]);
        std::fs::remove_file(&list).unwrap();
        std::fs::write(&list, bytes).unwrap();
        std::fs::set_permissions(&list, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    let saved = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    // With a copy it is there again.
    left(b"");
    assert_eq!(host.ok(&["projects", "list"]), saved);
    left(b"");
    std::fs::remove_file(state.join("restore.projects.flushed")).unwrap();
    assert!(!host.ok(&["projects", "list"]).contains("orbit"));
    assert_eq!(std::fs::read(state.join("restore.projects.aside-2")).unwrap(), b"");
    let told = || host.ok(&["list", "notifications", "--json"]);
    let said = told();
    assert!(said.matches("The list of projects was damaged").count() == 1 && said.contains("no good copy of restore.projects,") && said.contains(".aside-2") && said.contains(r#""unread":1"#), "{said}");
    assert!(host.ok(&["projects", "add", folder.to_str().unwrap()]).contains("orbit"));
    // The next start has nothing to say, and the list what was added.
    host.ok(&["shutdown"]);
    assert!(host.ok(&["projects", "list"]).contains("orbit"));
    assert!(!state.join("restore.projects.aside-3").exists() && told().matches("The list of projects was damaged").count() == 1);
}

#[test]
fn project_state_that_does_not_read_is_left_alone_and_blocks_no_shells() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::new();
    let saved = host.ok(&["projects", "add", host.0.to_str().unwrap()]);
    host.ok(&["shutdown"]);
    let path = host.0.join("state/restore.projects");
    let bytes = std::fs::read(&path).unwrap();
    let mode = || std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    let of = |mode| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    assert_eq!(mode(), 0o600);
    let barred = crate::barred::bar(&path);
    let refused = host.fails(&["projects", "list"]);
    assert!(refused.contains("Cannot read Projects") && refused.contains("restore.projects"), "{refused}");
    host.ok(&["open", "--", "sh"]);
    host.ok(&["write", "1", "echo still-''running\r"]);
    until(|| host.ok(&["read", "1"]).contains("still-running"));
    barred.open();
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    // One that others may read is the person's all the same, and theirs alone
    // from then on. And so is one that was shut.
    for shut in [0o644, 0o000] {
        host.ok(&["shutdown"]);
        of(shut);
        assert_eq!(host.ok(&["projects", "list"]), saved);
        assert_eq!((mode(), std::fs::read(&path).unwrap()), (0o600, bytes.clone()));
    }
}

/// A change goes to the one row that has the id. What stands behind it by the
/// same id or for the same folder is left out, and the file as it was is kept.
#[test]
fn a_row_by_the_id_or_the_folder_of_another_receives_no_change_and_costs_nobody_the_list() {
    let host = Host::new();
    for name in ["First", "Other"] {
        std::fs::create_dir(host.0.join(name)).unwrap();
        host.ok(&["projects", "add", name]);
    }
    let saved = host.ok(&["projects", "list"]);
    let first = field(&saved, "id");
    let other = field(saved.split_once(first).unwrap().1, "id");
    host.ok(&["shutdown"]);
    let path = host.0.join("state/restore.projects");
    let original = std::fs::read(&path).unwrap();
    let put = |bytes: &[u8]| {
        // No copy of it knows better.
        for file in [&path, &host.0.join("state/restore.projects.flushed")] {
            let _ = std::fs::remove_file(file);
            std::fs::write(file, bytes).unwrap();
        }
    };
    for (n, (from, to)) in [(other, first), ("Other", "First")].into_iter().enumerate() {
        let mut damaged = original.clone();
        let at = damaged.windows(from.len()).position(|chunk| chunk == from.as_bytes()).unwrap();
        damaged[at..at + from.len()].copy_from_slice(to.as_bytes());
        put(&damaged);
        let list = host.ok(&["projects", "list"]);
        assert!(list.contains(first) && !list.contains(other) && list.matches(r#""folder":"#).count() == 1, "{list}");
        assert_eq!(std::fs::read(host.0.join(format!("state/restore.projects.aside-{}", n + 1))).unwrap(), damaged);
        host.ok(&["projects", "forget", first]);
        assert!(!host.ok(&["projects", "list"]).contains(first));
        host.ok(&["shutdown"]);
    }
    put(&original);
    assert_eq!(host.ok(&["projects", "list"]), saved);
}

/// The program that answers an Ask has Moonship's program, and nobody's
/// leave to use it for this.
#[test]
fn a_provider_cannot_use_its_ask_to_read_or_change_unrelated_projects() {
    let host = Host::new();
    let (_, id) = host.saved_repo();
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
cat >/dev/null
unset MOONSHIP_TURN MOONSHIP_TERMINAL
if "$MOONSHIP_EXE" projects list >/dev/null 2>&1; then
    echo "Provider saw Projects."
elif "$MOONSHIP_EXE" projects add "$HOME" >/dev/null 2>&1; then
    echo "Provider changed Projects."
else
    echo "Ask stayed private."
fi
"#,
    );
    host.ok(&["projects", "open", &id]);
    let answer = host.ok(&["ask", "--parent", "1", "local", "Read the notes."]);
    assert!(answer.contains("Ask stayed private."), "{answer}");
    assert_eq!(host.ok(&["projects", "list"]).matches(r#""folder":"#).count(), 1);
    host.ok(&["write", "1", "\"$MOONSHIP_EXE\" projects list | grep -q 'Orbit' && echo shell-''can-list\r"]);
    until(|| host.ok(&["read", "1"]).contains("shell-can-list"));
}
