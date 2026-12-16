//! Exercise the native composer against a real, isolated checkout.
use super::*;

fn git(host: &Client, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git")
        .current_dir(host.0.join("Orbit"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &host.0)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn commit(host: &Client) {
    git(host, &["commit", "-qm", "First", "--allow-empty"]);
}

fn hover(app: &mut App, row: &str) {
    let (x, y) = app.center_of(row);
    app.ask(&format!("mouse move 0 {x} {y}"));
}

#[test]
fn visible_workspace_action_separates_terminals_in_one_plain_folder_without_making_a_repository() {
    let host = Client::new();
    let folder = host.0.join("Studio");
    std::fs::create_dir(&folder).unwrap();
    let out = host.command(&["open", "--", "cat"]).current_dir(&folder).output().unwrap();
    assert!(out.status.success());
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("project-create Studio "));
    app.ask("commit old draft");
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-shared "));
    assert!(!app.scene().contains("workspace base "));
    app.ask("commit Sketch 1");
    app.click("workspace create");
    until(|| app.scene().contains("workspace-row Sketch 1 ") && app.scene().contains("pane 2 "));
    app.ask("commit different draft");
    until(|| host.ok(&["read", "2"]).contains("different draft"));
    app.click("workspace-row Studio");
    until(|| app.scene().contains("pane 1 "));
    assert!(host.ok(&["read", "1"]).contains("old draft"));
    assert!(!host.ok(&["read", "1"]).contains("different draft"));
    app.click("project-create Studio");
    until(|| app.scene().contains("workspace-shared "));
    app.ask("commit sketch 1");
    assert!(!app.scene().contains("workspace create "));
    send_key(&mut app, 0x35, 0);
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

#[test]
fn return_creates_one_plain_workspace_and_does_not_fall_through_to_refresh() {
    let host = Client::new();
    terminal_in(&host, "Notes", "Original");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("project-row Notes "));
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-shared "));
    app.ask("commit Reading notes");
    assert!(app.scene().contains("workspace create "));
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("workspace-row Reading notes ") && app.scene().contains("pane 2 "));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
    assert!(host.ok(&["projects", "list"]).contains("Reading notes"));
}

#[test]
fn visible_workspace_action_opens_the_selected_project_and_preserves_the_written_name() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("leave");
    until(|| app.scene().contains("button nav-new-workspace "));
    let scene = app.scene();
    assert!(scene.contains("project-create Orbit ") && !scene.contains("project-add Orbit "), "{scene}");
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base main\n"));
    app.ask("commit Sidebar review");
    assert!(app.scene().contains("workspace-branch ms/sidebar-review"));
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    until(|| app.scene().contains("workspace-row Sidebar review "));
    assert_eq!(git(&host, &["branch", "--show-current"]).trim(), "main");
    app.click("workspace-row main");
    until(|| app.scene().contains("pane 1 "));
    app.click("workspace-row Sidebar review");
    until(|| app.scene().contains("pane 2 "));
    // A separate task starts where the project does. Only the row of a
    // checkout goes on from its branch.
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base main\n"));
    send_key(&mut app, 0x35, 0);
    hover(&mut app, "workspace-row Sidebar review");
    app.click("workspace-create Sidebar review");
    until(|| app.scene().contains("workspace-base ms/sidebar-review\n"));
    send_key(&mut app, 0x35, 0);
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

#[test]
fn a_moved_base_requires_an_explicit_retry_and_keeps_the_selected_branch_agent_and_name() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    git(&host, &["branch", "release"]);
    install_in(&host, ".local/bin/codex", "#!/bin/sh\ncat notes\nexec cat\n");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1160 680");
    until(|| app.scene().contains("project-row Orbit "));
    hover(&mut app, "project-row Orbit");
    // A local preview row can precede the host's Git workspace.
    until(|| app.scene().contains("project-create Orbit "));
    app.click("project-create Orbit");
    until(|| app.scene().contains("workspace-base main\n"));
    app.ask("commit Launch notes");
    app.click("workspace base");
    app.ask("commit Release");
    send_key(&mut app, 0x24, 0);
    app.click("workspace program");
    app.click("workspace use 1");
    git(&host, &["switch", "-q", "release"]);
    std::fs::write(host.0.join("Orbit/notes"), "Updated release notes").unwrap();
    git(&host, &["add", "notes"]);
    git(&host, &["commit", "-qm", "Notes"]);
    git(&host, &["switch", "-q", "main"]);
    app.click("workspace create");
    until(|| app.scene().contains("workspace-error Changed"));
    assert!(!host.0.join("Moonship Workspaces").exists());
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
    app.click("workspace refresh");
    until(|| app.scene().contains("workspace-base release\n"));
    let scene = app.scene();
    assert!(scene.contains("workspace-branch ms/launch-notes"), "{scene}");
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 1);
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    until(|| host.ok(&["read", "2"]).contains("Updated release notes"));
}

#[test]
fn a_saved_project_starts_an_agent_on_the_selected_computer_and_base_after_cd() {
    let pair = Pair::new();
    let host = &pair.there;
    terminal_in(&pair.here, "Orbit", "Local");
    let folder = host.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    git(host, &["init", "-q", "-b", "main"]);
    commit(host);
    git(host, &["branch", "ms/workspace-1"]);
    git(host, &["switch", "-qc", "release"]);
    std::fs::write(folder.join("notes"), "Release notes").unwrap();
    git(host, &["add", "notes"]);
    git(host, &["commit", "-qm", "Notes"]);
    git(host, &["switch", "-q", "main"]);
    std::fs::write(folder.join("draft"), "Private edit").unwrap();
    install_in(host, ".local/bin/codex", "#!/bin/sh\ncat notes\nexec cat\n");
    let opened = host.command(&["open", "--", "sh"]).current_dir(&folder).output().unwrap();
    assert!(opened.status.success());
    host.ok(&["write", "1", "cd / && pwd > \"$HOME/directory\"\r"]);
    until(|| host.0.join("directory").is_file());
    let listing = host.ok(&["projects", "list"]);
    let source = first_workspace(&listing);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1240 705");
    until(|| app.scene().contains(source));
    hover(&mut app, "project-row Orbit");
    app.click("project-create Orbit");
    until(|| app.scene().contains("workspace-branch ms/workspace-2\n"));
    let scene = app.scene();
    assert!(scene.contains(&format!("workspace-source {source}")), "{scene}");
    app.ask("commit Better search");
    app.click("workspace base");
    app.ask("commit Release");
    send_key(&mut app, 0x24, 0);
    app.click("workspace program");
    app.click("workspace use 1");
    app.ask("resize 430 460");
    assert!(app.scene().contains("workspace-branch ms/better-search"));
    maybe_save_frame(&mut app, &pair.here.0, "remote-agent-workspace");
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    until(|| host.ok(&["read", "2"]).contains("Release notes"));
    assert_eq!(git(host, &["branch", "--show-current"]).trim(), "main");
    assert_eq!(std::fs::read_to_string(folder.join("draft")).unwrap(), "Private edit");
    assert!(host.ok(&["projects", "list"]).contains("ms/better-search"));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    assert!(!pair.here.0.join("Moonship Workspaces").exists());
}

#[test]
fn the_project_header_uses_the_saved_root_and_each_row_uses_its_own_checkout() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    let linked = host.0.join("Chores");
    std::fs::create_dir(&folder).unwrap();
    git(&host, &["init", "-q", "-b", "main"]);
    commit(&host);
    git(&host, &["worktree", "add", "-q", "-b", "chores", linked.to_str().unwrap()]);
    let first = host.ok(&["projects", "add", linked.to_str().unwrap()]);
    let all = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let root = all.rsplit_once(r#""id":""#).unwrap().1.split('"').next().unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 735");
    until(|| app.scene().contains("workspace-row chores "));
    for (row, action, id, base) in [
        ("project-group Orbit", "project-create Orbit", root, "main"),
        ("workspace-row chores", "workspace-create chores", first_workspace(&first), "chores"),
    ] {
        hover(&mut app, row);
        app.click(action);
        until(|| app.scene().contains(&format!("workspace-base {base}\n")));
        let scene = app.scene();
        assert!(scene.contains(&format!("workspace-source {id}")), "{scene}");
        app.click("workspace back");
        assert!(!app.scene().contains("workspace create "));
    }
    assert_eq!(host.ok(&["projects", "list"]), all);
    assert_eq!(host.ok(&["layout"]), "");
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 2);
}

/// Keeps every reader of the repository waiting until it is opened: Git
/// reads a pipe that nobody has written to.
struct Gate(std::path::PathBuf);

impl Gate {
    fn close(host: &Client) -> Self {
        let pipe = host.0.join("gate");
        let _ = std::fs::remove_file(&pipe);
        // A file that is not there is no error, and the next Git waits.
        git(host, &["config", "include.path", pipe.to_str().unwrap()]);
        assert!(Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap().success());
        Self(pipe)
    }

    fn open(self) {
        self.open_after(|| {})
    }

    /// What `work` changes is seen by those that come after the first.
    fn open_after(self, work: impl FnOnce()) {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK of each system: it opens only for a reader.
        let flag = if cfg!(target_os = "macos") { 0x4 } else { 0o4000 };
        let writer = |path| std::fs::OpenOptions::new().write(true).custom_flags(flag).open(path).ok();
        let mut first = None;
        until(|| {
            first = writer(&self.0);
            first.is_some()
        });
        work();
        // Those that come now find an empty file.
        let old = self.0.with_extension("old");
        std::fs::rename(&self.0, &old).unwrap();
        std::fs::write(&self.0, "").unwrap();
        drop(first);
        // Of several that wait, the first close may let only one go on.
        until(|| writer(&old).is_none());
    }
}

#[test]
fn a_name_and_return_need_not_wait_until_the_branches_are_read() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    git(&host, &["branch", "ms/workspace-1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 900 620");
    until(|| app.scene().contains("project-row Orbit "));
    let gate = Gate::close(&host);
    app.click("button nav-new-workspace");
    let scene = app.scene();
    assert!(scene.contains("workspace-title Workspace 1\n") && !scene.contains("workspace-base "), "{scene}");
    app.ask("commit Quick fix");
    send_key(&mut app, 0x24, 0);
    let scene = app.scene();
    assert!(scene.contains("workspace-title Quick fix\n") && scene.contains("workspace create "), "{scene}");
    // Whoever goes on writing has not decided yet.
    app.ask("commit es");
    maybe_save_frame(&mut app, &host.0, "reading-branches");
    gate.open();
    until(|| app.scene().contains("workspace-branch ms/quick-fixes\n"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
    send_key(&mut app, 0x35, 0);

    let gate = Gate::close(&host);
    app.click("button nav-new-workspace");
    send_key(&mut app, 0x24, 0);
    assert!(app.scene().contains("workspace-title Workspace 1\n"), "{}", app.scene());
    gate.open();
    // The suggested name gives way to a branch nobody could see yet.
    until(|| app.scene().contains("pane 2 ") && !app.scene().contains("workspace title "));
    assert!(host.ok(&["projects", "list"]).contains("ms/workspace-2"));
    assert_eq!(git(&host, &["branch", "--list", "ms/*"]).lines().count(), 2);
}

#[test]
fn another_project_takes_the_written_name_and_agent_and_files_are_shared_when_asked() {
    let host = Client::new();
    install_in(&host, ".local/bin/codex", "#!/bin/sh\npwd\nexec cat\n");
    github_fixture(&host);
    commit(&host);
    terminal_in(&host, "Atlas", "Other");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1100 700");
    until(|| app.scene().contains("project-row Orbit ") && app.scene().contains("project-row Atlas "));
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base main\n"));
    assert!(app.scene().contains("workspace-project Orbit\n"));
    app.ask("commit Release notes");
    app.click("workspace program");
    maybe_save_frame(&mut app, &host.0, "new-workspace-programs");
    app.click("workspace use 1");
    app.click("workspace project");
    maybe_save_frame(&mut app, &host.0, "new-workspace-projects");
    // It opens on the project it is for, so Return changes nothing.
    send_key(&mut app, 0x24, 0);
    assert!(app.scene().contains("workspace-branch ms/release-notes\n"), "{}", app.scene());
    app.click("workspace project");
    app.ask("commit atl");
    send_key(&mut app, 0x24, 0);
    let scene = app.scene();
    for line in ["workspace-project Atlas\n", "workspace-title Release notes\n", "workspace-shared "] {
        assert!(scene.contains(line), "{line}: {scene}");
    }
    maybe_save_frame(&mut app, &host.0, "new-workspace-plain-folder");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("workspace-row Release notes ") && app.scene().contains("pane 3 "));
    let folder = host.0.join("Atlas").canonicalize().unwrap();
    until(|| host.ok(&["read", "3"]).replace('\n', "").contains(folder.to_str().unwrap()));

    // A repository can be shared as well, and is not touched.
    app.click("project-row Orbit");
    until(|| app.scene().contains("pane 1 "));
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base main\n"));
    app.ask("commit Reading");
    app.click("workspace base");
    maybe_save_frame(&mut app, &host.0, "new-workspace-start-from");
    app.click("workspace share");
    let scene = app.scene();
    assert!(scene.contains("workspace-shared ") && !scene.contains("workspace-branch "), "{scene}");
    maybe_save_frame(&mut app, &host.0, "new-workspace-same-folder");
    app.click("workspace create");
    until(|| app.scene().contains("workspace-row Reading ") && app.scene().contains("pane 4 "));
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 1);
    assert_eq!(git(&host, &["branch"]).lines().count(), 1);
    // The agent chosen last is offered again.
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    until(|| host.ok(&["read", "4"]).replace('\n', "").contains(folder.to_str().unwrap()));
}

#[test]
fn a_folder_opened_from_the_form_becomes_its_project_and_escape_goes_back_one_step() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    host.ok(&["close", "1"]);
    std::fs::create_dir(host.0.join("Studio")).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 900 640");
    until(|| app.scene().contains("project-row Orbit "));
    // No Terminal is in front, so the project used last or the first one is.
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base main\n"));
    app.ask("commit Sketches");
    app.click("workspace project");
    app.click("workspace browse");
    until(|| app.scene().contains("workspace openfolder ") && app.scene().contains("workspace folder "));
    maybe_save_frame(&mut app, &host.0, "new-workspace-open-folder");
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("workspace take 0 "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("workspace-branch ms/sketches\n"), "{}", app.scene());
    app.click("workspace project");
    app.click("workspace browse");
    until(|| app.scene().contains("workspace folder "));
    app.ask("commit Studio");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("workspace up ") && app.scene().contains("workspace openfolder "));
    app.click("workspace openfolder");
    until(|| app.scene().contains("workspace-project Studio\n"));
    let scene = app.scene();
    assert!(scene.contains("workspace-title Sketches\n") && scene.contains("workspace-shared "), "{scene}");
    app.click("workspace create");
    until(|| app.scene().contains("workspace-row Sketches ") && app.scene().contains("pane 2 "));
    assert_eq!(std::fs::read_dir(host.0.join("Studio")).unwrap().count(), 0);
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn the_list_of_branches_leads_to_the_same_form_and_back() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 900 640");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-workspaces");
    until(|| app.scene().contains("workspace new "));
    app.click("workspace new");
    until(|| app.scene().contains("workspace-base main\n"));
    assert!(app.scene().contains("workspace-project Orbit\n"));
    send_key(&mut app, 0x35, 0);
    until(|| app.scene().contains("workspace row 0 "));
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("\nworkspaces "), "{}", app.scene());
}

#[test]
fn a_creation_that_was_put_away_shows_on_the_button_until_it_is_over() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 900 620");
    until(|| app.scene().contains("project-row Orbit "));
    let put_away = |app: &mut App, name: &str| {
        app.click("button nav-new-workspace");
        until(|| app.scene().contains("workspace-base main\n"));
        app.ask(&format!("commit {name}"));
        let gate = Gate::close(&host);
        send_key(app, 0x24, 0);
        send_key(app, 0x35, 0);
        let scene = app.scene();
        assert!(scene.contains("workspace-away Underway\n") && !scene.contains("workspace title "), "{scene}");
        gate
    };
    let gate = put_away(&mut app, "Slow one");
    maybe_save_frame(&mut app, &host.0, "creating-out-of-sight");
    app.ask("commit meanwhile");
    // The button brings it back, with nothing to send again.
    app.click("button nav-new-workspace");
    let scene = app.scene();
    assert!(scene.contains("workspace-title Slow one\n") && !scene.contains("workspace-away "), "{scene}");
    send_key(&mut app, 0x24, 0);
    send_key(&mut app, 0x35, 0);
    gate.open();
    until(|| app.scene().contains("workspace-row Slow one ") && !app.scene().contains("workspace-away "));
    // The user stays where they are by now.
    assert!(app.scene().contains("pane 1 "), "{}", app.scene());
    until(|| host.ok(&["read", "1"]).contains("meanwhile"));
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 2);

    let gate = put_away(&mut app, "Lost");
    let head = host.0.join("Orbit/.git/HEAD");
    let kept = std::fs::read(&head).unwrap();
    gate.open_after(|| std::fs::remove_file(&head).unwrap());
    until(|| app.scene().contains("workspace-away Failed\n"));
    maybe_save_frame(&mut app, &host.0, "not-created-out-of-sight");
    app.click("button nav-new-workspace");
    let scene = app.scene();
    assert!(scene.contains("workspace-title Lost\n") && scene.contains("workspace-error "), "{scene}");
    // It can be tried again from there once the repository is back.
    std::fs::write(&head, kept).unwrap();
    app.click("workspace create");
    until(|| app.scene().contains("workspace-row Lost ") && app.scene().contains("pane 3 "));
}

#[test]
fn a_narrow_window_names_its_project_and_makes_a_workspace_in_it() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 389 620");
    let place = |app: &mut App, name: &str| {
        app.scene().lines().any(|line| line.starts_with("bar-info place ") && line.ends_with(name))
    };
    until(|| place(&mut app, " Orbit"));
    maybe_save_frame(&mut app, &host.0, "narrow-project");
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base main\n"));
    app.ask("commit Small screens");
    maybe_save_frame(&mut app, &host.0, "narrow-new-workspace");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("pane 2 "));
    until(|| place(&mut app, "Small screens"));
    maybe_save_frame(&mut app, &host.0, "narrow-workspace");
    // The way back to the others is the same button.
    app.click("button terminals");
    app.click("choice 1");
    until(|| place(&mut app, " Orbit"));

    // The folder keeps the project's name once another workspace uses its
    // files as well.
    let listing = host.ok(&["projects", "list"]);
    let own = listing.split(r#"{"id":""#).find(|row| row.contains(r#""branch":"main""#)).unwrap();
    host.ok(&["projects", "share", &own[..32], "Reading"]);
    host.ok(&["focus", "1"]);
    app.ask("resize 1180 760");
    until(|| app.scene().contains("workspace-row Reading "));
    app.ask("resize 389 620");
    until(|| place(&mut app, " Orbit"));
    app.click("button terminals");
    app.click("choice 3");
    until(|| place(&mut app, "Reading"));
}

#[test]
fn the_terminal_of_a_new_workspace_has_the_window_and_the_first_keys() {
    let host = Client::new();
    install_in(
        &host,
        ".local/bin/codex",
        "#!/bin/sh\nnote() { stty size >> \"$HOME/sizes\"; }\nnote\ntrap note WINCH\nwhile :; do sleep 0.05; done\n",
    );
    github_fixture(&host);
    commit(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1180 760");
    until(|| app.scene().contains("project-row Orbit "));
    // Nothing was done in this window yet, so no Terminal has its size.
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base main\n"));
    app.click("workspace program");
    app.click("workspace use 1");
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    let last = || std::fs::read_to_string(host.0.join("sizes")).unwrap_or_default().lines().last().unwrap_or("").to_owned();
    until(|| last().split(' ').next().is_some_and(|rows| rows.parse::<u16>().is_ok_and(|rows| rows > 30)));

    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base main\n"));
    app.ask("commit Typed ahead");
    app.click("workspace program");
    app.click("workspace use 0");
    app.click("workspace create");
    until(|| !app.scene().contains("\nworkspaces "));
    app.ask("commit echo early > \"$HOME/early\"");
    send_key(&mut app, 0x24, 0);
    until(|| std::fs::read_to_string(host.0.join("early")).is_ok_and(|text| text == "early\n"));
    assert!(host.ok(&["read", "1"]).trim().is_empty());
}
