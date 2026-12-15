use super::*;

#[test]
fn shared_folder_older_bridge_clients_receive_one_folder_and_all_of_its_terminals() {
    let (there, here) = (Host::new(), Host::new());
    let (main, _) = there.with_bot();
    here.bridge_to(&there);
    there.ok(&["projects", "open", &main]);
    there.ok(&["projects", "share", &main, "Review"]);
    let listing = there.ok(&["projects", "list"]);
    let second = field(listing.split_once(main.as_str()).unwrap().1, "id");
    let note = r#"Look at "workspace" and "shared":true."#;
    let detailed = there.ok(&["projects", "bot-add", second, "Review bot", "local", note]);
    // One ordinary list call. Legacy decoders reject a repeated folder,
    // duplicate terminal ownership or an unknown workspace on any bot.
    let mut call = vec![56];
    call.extend(1u32.to_le_bytes());
    call.extend(4u32.to_le_bytes());
    call.extend(b"list");
    let raw = here.frame(&call).read();
    assert_eq!(raw[0], 18);
    let json = std::str::from_utf8(&raw[5..]).unwrap();
    let (legacy, nested) = json.split_once(r#","workspaceCatalog":"#).expect("missing separate catalog");
    assert_eq!(nested.strip_suffix('}'), Some(detailed.as_str()));
    assert_eq!(legacy.matches(r#""folder":"#).count(), 1);
    assert!(legacy.contains(r#""terminals":[1,2]"#));
    assert_eq!(legacy.matches(&format!(r#""workspace":"{main}""#)).count(), 2);
    assert!(!legacy.contains(second));
    assert!(legacy.contains(r#"Look at \"workspace\" and \"shared\":true."#));
    assert_eq!(here.ok(&["--on", "studio", "projects", "list"]), detailed);
    let updated = here.ok(&["--on", "studio", "projects", "move", second, "review"]);
    assert_eq!(updated, there.ok(&["projects", "list"]));
    assert_eq!(updated.matches(r#""stage":"review""#).count(), 1);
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

#[test]
fn a_shell_can_still_split_if_projects_became_unreadable_during_handoff() {
    let (there, here) = (Host::new(), Host::new());
    let saved = there.ok(&["projects", "add", "~"]);
    there.ok(&["projects", "open", field(&saved, "id")]);
    here.bridge_to(&there);
    let path = there.0.join("state/restore.projects");
    let backup = there.0.join("original");
    std::fs::rename(&path, &backup).unwrap();
    std::fs::create_dir(&path).unwrap();
    there.ok(&["handoff"]);
    assert!(there.fails(&["projects", "list"]).contains("Cannot read Projects"));
    assert_eq!(here.client(27, &[1, 1, 0, 0, 0]).read(), [1, 2, 0, 0, 0]);
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(backup, path).unwrap();
    there.ok(&["handoff"]);
    assert_eq!(there.ok(&["projects", "list"]), saved.replace("terminals\":[]", "terminals\":[1,2]"));
}

#[test]
fn a_bridge_follower_learns_about_changes_elsewhere_without_receiving_private_content() {
    let (there, here) = (Host::new(), Host::new());
    here.bridge_to(&there);
    let mut watcher = here.client(19, &[]);
    let first = watcher.projects_revision();
    let (_, id) = there.with_github();
    let added = watcher.projects_revision();
    assert_ne!(first, added);
    assert_eq!(added, here.client(12, &[]).projects_revision());
    there.ok(&["projects", "move", &id, "review"]);
    let moved = watcher.projects_revision();
    assert_ne!(added, moved);
    there.ok(&["projects", "link", &id, "team/Orbit#5"]);
    let linked = watcher.projects_revision();
    assert_ne!(linked, moved);
    there.ok(&["projects", "list"]);
    assert_eq!(linked, here.client(12, &[]).projects_revision());
    there.install(".config/moonship/agents/local", include_str!("local"));
    let bot = there.ok(&["projects", "bot-add", &id, "Private name", "local", "Read the local notes."]);
    let profile = watcher.read();
    assert_eq!(profile.len(), 1 + 5 * 4 + 2 * 8);
    assert!(!String::from_utf8_lossy(&profile).contains("Private name"));
    let saved = u64::from_le_bytes(*profile.last_chunk().unwrap());
    assert_ne!(saved, linked);
    there.ok(&["projects", "bot-run", bot_id(&bot), ""]);
    let running = watcher.projects_revision();
    assert_ne!(saved, running);
    there.wait_status("answered");
    let answered = here.client(12, &[]).projects_revision();
    assert_ne!(saved, answered);
    there.ok(&["close", "1"]);
    assert_ne!(answered, here.client(12, &[]).projects_revision());
}

#[test]
fn a_standalone_bot_keeps_its_messages_out_of_the_legacy_inbox_on_a_bridge() {
    let (there, here) = (Host::new(), Host::new());
    let (_, bot) = there.with_bot();
    here.bridge_to(&there);
    there.ok(&["projects", "bot-run", &bot, "Bot message"]);
    there.wait_status("answered");
    let overview = || here.client(40, &[14]).read();
    assert_eq!(overview().len(), 5);
    let sidebar = here.client(12, &[]).read();
    let revisions = &sidebar[sidebar.len() - 16..];
    assert_eq!(&revisions[..8], [0; 8]);
    assert_ne!(&revisions[8..], [0; 8]);
    there.ok(&["open", "--", "sh"]);
    there.ok(&["ask", "--parent", "2", "local", "Read the local notes. Regular question."]);
    let ordinary = overview();
    assert_eq!(&ordinary[..5], [22, 1, 0, 0, 0]);
    let text = String::from_utf8_lossy(&ordinary);
    assert!(text.contains("Regular question.") && !text.contains("Bot message"));
    let messages = here.ok(&["--on", "studio", "projects", "bot-history", &bot]);
    assert!(messages.contains("Bot message") && !messages.contains("Regular question."));
}

#[test]
fn a_bot_terminal_reports_its_blocked_status_without_offering_legacy_inbox_controls() {
    let (there, here) = (Host::new(), Host::new());
    let bot = clarifying_bot(&there);
    here.bridge_to(&there);
    there.ok(&["projects", "bot-run", &bot, ""]);
    there.wait_status("needs_input");
    until(|| there.ok(&["status"]).contains("blocked"));
    let mut sidebar = here.client(19, &[]);
    assert_eq!(sidebar.read()[0], 13);
    let facts = sidebar.read();
    assert_eq!(&facts[..5], [14, 1, 0, 0, 0]);
    assert!(String::from_utf8_lossy(&facts).contains("blocked"));
    // The old conversation flag follows the terminal's name when set.
    assert!(facts.ends_with(b"Scout"));
    here.ok(&["--on", "studio", "write", "1", "notes.txt\r"]);
    there.wait_status("answered");
    assert!(there.ok(&["projects", "bot-history", &bot]).contains("Checked the notes."));
}

#[test]
fn listing_or_reapplying_unchanged_card_values_does_not_trigger_another_refresh() {
    let (there, here) = (Host::new(), Host::new());
    here.bridge_to(&there);
    let added = there.ok(&["projects", "add", "~"]);
    let id = field(&added, "id");
    let revision = || here.client(12, &[]).projects_revision();
    let initial = revision();
    assert_eq!(there.ok(&["projects", "list"]), added);
    assert_eq!(there.ok(&["projects", "add", "~"]), added);
    assert_eq!(there.ok(&["projects", "move", id, "doing"]), added);
    assert_eq!(there.ok(&["projects", "link", id, ""]), added);
    assert_eq!(revision(), initial);
}

#[test]
fn saving_an_unchanged_manual_bot_keeps_its_drafts_valid() {
    let (there, here) = (Host::new(), Host::new());
    let (_, bot) = there.with_bot();
    here.bridge_to(&there);
    let revision = || here.client(12, &[]).projects_revision();
    let initial = revision();
    let list = there.ok(&["projects", "list"]);
    let token = field(&list, "revision");
    let edit = ["projects", "bot-edit", &bot, "Scout", "local", "Read the local notes.", token];
    assert_eq!(there.ok(&edit), list);
    assert_eq!(there.ok(&["projects", "bot-schedule", &bot, "0", token]), list);
    assert_eq!(revision(), initial);
    assert!(here.ok(&["--on", "studio", "projects", "bot-run", &bot, "", token]).contains(r#""terminal":1"#));
    there.wait_status("answered");
}

#[test]
fn a_stale_draft_cannot_be_sent_to_a_different_bot_agent() {
    let (there, here) = (Host::new(), Host::new());
    let (_, bot) = there.with_bot();
    there.install(".config/moonship/agents/other", "#!/bin/sh\ncat > \"$HOME/received\"\necho 'Other agent.'\n");
    here.bridge_to(&there);
    let draft = here.ok(&["--on", "studio", "projects", "list"]);
    let revision = field(&draft, "revision");
    let edited = there.ok(&["projects", "bot-edit", &bot, "Reader", "other", "Check headings."]);
    let fresh = field(&edited, "revision");
    assert_ne!(revision, fresh);
    let send = |v| here.run(&["--on", "studio", "projects", "bot-run", &bot, "Check notes.", v]);
    let stale = send(revision);
    assert!(!stale.status.success());
    assert!(String::from_utf8_lossy(&stale.stderr).contains("This bot has changed"));
    assert_eq!(there.ok(&["layout"]), "");
    assert_eq!(there.ok(&["projects", "bot-history", &bot]), r#"{"version":1,"messages":[]}"#);
    assert!(!there.0.join("received").exists());
    assert!(send(fresh).status.success());
    there.wait_status("answered");
    assert!(std::fs::read_to_string(there.0.join("received")).unwrap().contains("Check notes."));
}

#[test]
fn a_reply_is_bound_to_the_question_the_person_saw_even_after_another_client_answers() {
    let (there, here) = (Host::new(), Host::new());
    let bot = clarifying_bot(&there);
    here.bridge_to(&there);
    let list = || here.ok(&["--on", "studio", "projects", "list"]);
    let send = |v| ["--on", "studio", "projects", "bot-run", &bot, "notes.txt", v];
    let old = list();
    std::fs::write(there.0.join("busy"), "").unwrap();
    there.ok(&["projects", "bot-run", &bot, "", field(&old, "revision")]);
    there.wait_status("running");
    let running = list();
    std::fs::remove_file(there.0.join("busy")).unwrap();
    there.wait_status("needs_input");
    let waiting = list();
    assert_ne!(field(&old, "revision"), field(&running, "revision"));
    assert_ne!(field(&waiting, "revision"), field(&running, "revision"));
    assert!(here.fails(&send(field(&running, "revision"))).contains("This bot has changed"));
    assert_eq!(list(), waiting);
    let answer = send(field(&waiting, "revision"));
    here.ok(&answer);
    there.wait_status("answered");
    let history = there.ok(&["projects", "bot-history", &bot]);
    assert!(history.contains("Checked the notes."));
    assert!(here.fails(&answer).contains("This bot has changed"));
    assert_eq!(there.ok(&["projects", "bot-history", &bot]), history);
    let answered = list();
    there.ok(&["close", "1"]);
    assert!(here.fails(&send(field(&answered, "revision"))).contains("This bot has changed"));
    assert_eq!(there.ok(&["layout"]), "");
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
        let switched = follower.projects_revision();
        assert_ne!(switched, revision);
        revision = switched;
        let list = here.ok(&["--on", "studio", "projects", "list"]);
        assert_eq!(field(&list, "branch"), name);
        assert_eq!(field(&list, "id"), field(&saved, "id"));
        assert!(list.contains(r#""terminals":[1]"#));
    }
    there.ok(&["write", "1", "git -c core.hooksPath=/dev/null switch -c in-terminal\r"]);
    assert_ne!(revision, follower.projects_revision());
    assert_eq!(field(&here.ok(&["--on", "studio", "projects", "list"]), "branch"), "in-terminal");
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
    git(&folder, &["status", "--porcelain"]);
    git(&folder, &["update-index", "--refresh"]);
    git(&folder, &["symbolic-ref", "HEAD", "refs/heads/main"]);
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
    let opened = follower.projects_revision();
    assert_ne!(first, opened);
    git(&linked, &["switch", "-c", "tasks/linked"]);
    let switched = follower.projects_revision();
    assert_ne!(opened, switched);
    let list = || here.ok(&["--on", "studio", "projects", "list"]);
    assert_eq!(field(&list(), "branch"), "tasks/linked");
    assert_eq!(field(&list(), "root"), main.to_str().unwrap());
    there.ok(&["handoff"]);
    let restored = follower.projects_revision();
    assert_ne!(switched, restored);
    git(&linked, &["switch", "--detach"]);
    assert_ne!(restored, follower.projects_revision());
    assert_eq!(field(&list(), "branch"), "");
    there.ok(&["close", "1"]);
    let closed = follower.projects_revision();
    git(&linked, &["switch", "parallel"]);
    assert_ne!(closed, follower.projects_revision());
    assert_eq!(field(&list(), "branch"), "parallel");
    assert_eq!(std::fs::read_to_string(main.join(".git/HEAD")).unwrap(), "ref: refs/heads/main\n");
}

#[test]
fn a_burst_of_atomic_head_replacements_cannot_drop_the_next_switch() {
    let (there, here) = (Host::new(), Host::new());
    let folder = there.repo();
    there.ok(&["projects", "add", folder.to_str().unwrap()]);
    here.bridge_to(&there);
    let mut follower = here.client(19, &[]);
    let before = follower.projects_revision();
    let head = folder.join(".git/HEAD");
    let lock = folder.join(".git/HEAD.lock");
    for _ in 0..512 {
        std::fs::write(&lock, "ref: refs/heads/main\n").unwrap();
        std::fs::rename(&lock, &head).unwrap();
    }
    assert_eq!(here.client(12, &[]).projects_revision(), before);
    git(&folder, &["switch", "-c", "after-the-burst"]);
    assert_ne!(follower.projects_revision(), before);
    assert_eq!(field(&there.ok(&["projects", "list"]), "branch"), "after-the-burst");
}
