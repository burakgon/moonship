//! Desktop journey. All content is synthetic and the provider is a
//! disposable shell script. No account, API key or AI service needed.
use super::*;
use std::os::unix::fs::PermissionsExt;

fn provider(c: &Client) {
    let bin = c.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let cmd = bin.join("codex");
    std::fs::write(
        &cmd,
        r#"#!/bin/sh
if [ "$1" = app-server ]; then
    read -r init && read -r ready && read -r list || exit 19
    echo '{"id":2,"result":{"data":[{"model":"review","displayName":"Code review","supportedReasoningEfforts":[{"reasoningEffort":"low"},{"reasoningEffort":"high"}],"defaultReasoningEffort":"high"},{"model":"fast","displayName":"Quick reply"}]}}'
    exit 0
fi
input=$(cat)
case "$input" in
 *"Use my configured model"*)
   printf '%s\n' "$@" > "$HOME/configured-model-arguments"
   echo 'Configuration checked.';;
 *"Which platform"*) grep -q "Tablet" <<EOF || exit 21
$input
EOF
 echo 'Verified the reply. Tablet layout passed 12 checks.';;
 *"Review the layout"*)
 if echo "$input" | grep -q 'Wait for approval'; then
   while [ ! -f "$HOME/release" ]; do sleep 0.05; done
 fi
 token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
 printf '{"moonship":"%s","clarify":"Which platform should I check first?"}\n' "$token";;
 *) echo 'Verified all 28 parsing fixtures. The sample config accepts UTF-8.';;
esac
"#,
    )
    .unwrap();
    std::fs::set_permissions(cmd, std::fs::Permissions::from_mode(0o700)).unwrap();
}

fn interactive(c: &Client, working: &str, name: &str) -> String {
    let script = format!(
        r#"printf '\033]2;{name}\007\033]7501;state=working:app={working}\007'
    "$MOONSHIP_EXE" signal open f1 2 || exit 1
    echo ready
    read -r _
    "$MOONSHIP_EXE" signal resolve f1 1 || exit 2
    read -r _
    "$MOONSHIP_EXE" signal resolve f1 || exit 3
    echo resolved
    exec cat"#
    );
    let id = c.ok(&["open", "--", "sh", "-c", &script]).trim().to_owned();
    until(|| c.ok(&["read", &id]).contains("ready"));
    id
}

fn background(c: &Client, parent: &str, text: &str) -> String {
    let project = c.0.join("Orbit");
    std::fs::create_dir_all(&project).unwrap();
    let out = c
        .command(&["ask", "--tab", "--async", "--parent", parent, "codex", text])
        .current_dir(project)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[track_caller]
fn see(app: &mut App, what: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    loop {
        let scene = app.scene();
        if scene.contains(what) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "missing {what} in {scene}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn open_questions_stay_visible_and_a_human_reply_still_returns_to_the_original_agent() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let first = background(&c, parent, "Review the layout on a phone and a tablet");
    until(|| {
        c.ok(&["inbox", "--parent", parent, "--json"])
            .contains("Which platform")
    });
    let second = background(&c, parent, "Check the parser against the fixtures");
    until(|| c.ok(&["inbox", "--parent", parent, "--json"]).contains("28 parsing"));
    let interactive = interactive(&c, "pi", "Polish keyboard navigation");
    c.ok(&[
        "open",
        "--",
        "sh",
        "-c",
        r"printf '\033]2;Validate changes\007\033]7501;state=working:app=claude\007'; exec cat",
    ]);
    c.ok(&["focus", parent]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1120 764");
    see(&mut app, &format!("pane {parent} "));
    see(&mut app, "button nav-agents ");
    maybe_save_frame(&mut app, &c.0, "agents-workspace");
    app.click("button nav-agents");
    see(&mut app, "inbox row local 2 ");
    see(&mut app, "inbox row local 3 ");
    see(&mut app, &format!("inbox row local {interactive} "));
    maybe_save_frame(&mut app, &c.0, "inbox-home");
    app.ask("commit layout");
    assert!(!app.scene().contains("inbox row local 3 "));
    app.click("inbox row local 2");
    see(&mut app, "inbox answer ");
    app.ask("commit Tablet");
    maybe_save_frame(&mut app, &c.0, "inbox-answer");
    app.ask("resize 345 384");
    maybe_save_frame(&mut app, &c.0, "inbox-compact");
    let unread = c.ok(&["inbox", "--parent", parent, "--json"]);
    assert!(unread.contains(&first) && unread.contains(&second), "{unread}");
    app.click("inbox send");
    until(|| {
        c.ok(&["inbox", "--parent", parent, "--json"])
            .contains("Tablet layout passed")
    });
    assert!(
        !c.run(&["reply", "--parent", parent, &first, "Different"])
            .status
            .success()
    );
    let history = c.ok(&["history", "--json", &first]);
    assert!(history.contains("Tablet") && history.contains("clarified"), "{history}");
    assert!(c.ok(&["inbox", "--parent", parent, "--json"]).contains(&second));
    assert!(c.ok(&["read", parent]).trim().is_empty());
    assert!(c.ok(&["layout"]).contains(&format!("focus {parent}\n")));
}

#[test]
fn a_folded_computers_question_targets_its_own_terminal_and_can_be_dismissed_without_input() {
    let pair = Pair::new();
    let id = pair.here.ok(&["open", "--", "cat"]);
    let there = interactive(&pair.there, "pi", "Android preview");
    assert_eq!(id.trim(), there);
    pair.run(&["--on", "studio", "layout"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1120 710");
    see(&mut app, "machine-fold studio");
    app.click("machine-fold studio");
    app.ask("agent-inbox");
    see(&mut app, "inbox row studio 1 ");
    app.click("inbox row studio 1");
    see(&mut app, "inbox dismiss ");
    maybe_save_frame(&mut app, &pair.here.0, "inbox-interactive");
    app.click("inbox visit");
    see(&mut app, "bridge studio 0 0 0 0 online");
    app.ask("agent-inbox");
    see(&mut app, "inbox row studio 1 ");
    app.click("inbox row studio 1");
    see(&mut app, "inbox dismiss ");
    pair.there.ok(&["write", &there, "\n"]);
    see(&mut app, "inbox questions 1\n");
    app.click("inbox dismiss");
    until(|| {
        pair.there
            .ok(&["agents", "--json"])
            .contains(r#""openAsyncQuestions":0"#)
    });
    assert!(pair.here.ok(&["read", id.trim()]).trim().is_empty());
    assert!(!pair.there.ok(&["read", &there]).contains("resolved"));
}

#[test]
fn a_question_that_arrives_on_the_open_page_can_be_answered_after_hiding_the_window() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let id = background(&c, parent, "Review the layout. Wait for approval.");
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 925 652");
    see(&mut app, &format!("pane {parent} "));
    app.ask("agent-inbox");
    see(&mut app, "inbox row local 2 ");
    app.ask("key down 24 0 - - -");
    see(&mut app, "inbox cancel ");
    assert!(!app.scene().contains("inbox answer "));
    std::fs::write(c.0.join("release"), "ok").unwrap();
    see(&mut app, "inbox answer ");
    app.ask("commit Tablet");
    see(&mut app, "inbox send ");
    app.click("inbox cancel");
    see(&mut app, "inbox confirm ");
    app.ask("commit This should never be included");
    app.ask("key down 35 0 - - -");
    see(&mut app, "inbox send ");
    app.click("inbox close");
    assert!(!app.scene().contains("agent-inbox "));
    app.ask("agent-inbox");
    see(&mut app, "inbox row local 2 ");
    app.click("inbox row local 2");
    see(&mut app, "inbox send ");
    app.ask("key down 24 0 - - -");
    until(|| {
        c.ok(&["inbox", "--parent", parent, "--json"])
            .contains("Tablet layout passed")
    });
    let out = c.ok(&["history", "--json", &id]);
    assert!(!out.contains("This should never"), "{out}");
    assert!(c.ok(&["read", parent]).trim().is_empty());
}

#[test]
fn another_client_answering_disables_send_but_leaves_the_local_draft_available() {
    let c = Client::new();
    provider(&c);
    std::fs::create_dir_all(c.0.join("config")).unwrap();
    std::fs::write(c.0.join("config/settings"), "theme = light\n").unwrap();
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let id = background(&c, parent, "Review the layout");
    until(|| {
        c.ok(&["inbox", "--parent", parent, "--json"])
            .contains("Which platform")
    });
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1000 705");
    see(&mut app, &format!("pane {parent} "));
    app.ask("agent-inbox");
    see(&mut app, "inbox row local 2 ");
    app.click("inbox row local 2");
    see(&mut app, "inbox answer ");
    app.ask("commit Check the phone first");
    see(&mut app, "inbox send ");
    c.ok(&["reply", "--async", "--parent", parent, &id, "Tablet"]);
    until(|| {
        c.ok(&["inbox", "--parent", parent, "--json"])
            .contains("Tablet layout passed")
    });
    see(&mut app, "inbox discard ");
    let s = app.scene();
    assert!(s.contains("inbox answer ") && !s.contains("inbox send "), "{s}");
    maybe_save_frame(&mut app, &c.0, "inbox-draft");
    app.ask("key down 24 0 - - -");
    assert!(app.scene().contains("inbox discard "));
    app.click("inbox back");
    see(&mut app, "inbox draft ");
    app.click("inbox draft");
    see(&mut app, "inbox discard ");
    app.click("inbox discard");
    assert!(!app.scene().contains("inbox discard "));
    assert!(!c.ok(&["history", "--json", &id]).contains("Check the phone"));
    assert!(c.ok(&["read", parent]).trim().is_empty());
}

#[test]
fn stopping_requires_confirmation_even_with_the_smallest_window() {
    let c = Client::new();
    provider(&c);
    let p = c.ok(&["open", "--", "cat"]);
    let p = p.trim();
    let id = background(&c, p, "Review the layout. Wait for approval.");
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 320 240");
    see(&mut app, &format!("pane {p} "));
    app.ask("agent-inbox");
    see(&mut app, "inbox row local 2 ");
    app.click("inbox row local 2");
    see(&mut app, "inbox cancel ");
    app.click("inbox cancel");
    see(&mut app, "inbox confirm ");
    maybe_save_frame(&mut app, &c.0, "inbox-stop");
    app.click("inbox confirm");
    until(|| c.ok(&["history", "--json", &id]).contains("cancelled"));
    assert!(c.ok(&["read", p]).trim().is_empty());
}

#[test]
fn the_composer_can_open_a_managed_task_in_a_tab_on_the_selected_computer() {
    let pair = Pair::new();
    let program = pair.there.0.join(".config/moonship/agents/orbit");
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::write(&program, "#!/bin/sh\ncat >/dev/null\necho 'Preview ready'\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    let parent = pair.there.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", parent)));
    let button = "button nav-new-task";
    see(&mut app, button);
    app.right_click(button);
    app.ask("context-choose Message orbit…");
    see(&mut app, "composer field ");
    app.ask("commit Preview the tablet layout on this branch");
    app.click("composer separate");
    see(&mut app, "composer tab on");
    app.ask("resize 980 680");
    maybe_save_frame(&mut app, &pair.here.0, "compose-tab");
    app.ask("resize 320 240");
    maybe_save_frame(&mut app, &pair.here.0, "compose-tab-compact");
    app.click("composer send");
    until(|| pair.there.ok(&["layout"]).contains("tab 2\n"));
    until(|| pair.there.ok(&["read", "2"]).contains("Preview ready"));
    assert!(!pair.there.ok(&["layout"]).contains("helper "));
    assert!(!pair.here.ok(&["layout"]).contains("tab 2"));
    see(&mut app, "button terminals ");
    assert!(!app.scene().contains("edge sidebar"));
    maybe_save_frame(&mut app, &pair.here.0, "compact-result");
    app.click("button terminals");
    see(&mut app, "switcher card ");
    app.ask("commit #1");
    maybe_save_frame(&mut app, &pair.here.0, "compact-picker");
    send_key(&mut app, 0x24, 0);
    see(&mut app, "pane 1 ");
    assert!(!app.scene().contains("switcher card "));
    app.ask("agent-inbox");
    see(&mut app, "inbox row studio 2 ");
}

fn interactive_tools(c: &Client, name: &str) {
    let bin = c.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let cmd = bin.join(name);
    std::fs::write(
        &cmd,
        r#"#!/bin/sh
printf '%s\n' "$@" > "$HOME/launch-options"
pwd > "$HOME/launch-path"
echo "$MOONSHIP_TERMINAL" >> "$HOME/launch-count"
echo "Interactive client ready"
exec cat
"#,
    )
    .unwrap();
    std::fs::set_permissions(cmd, std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn new_agent_tab_explains_options_and_sends_them_only_to_the_chosen_client() {
    let c = Client::new();
    for agent in ["codex", "claude", "pi", "opencode"] {
        interactive_tools(&c, agent);
    }
    let project = c.0.join("Lunar atlas");
    std::fs::create_dir_all(&project).unwrap();
    let project = project.canonicalize().unwrap();
    let out = c
        .command(&["open", "--", "cat"])
        .current_dir(&project)
        .output()
        .unwrap();
    assert!(out.status.success());
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1096 734");
    see(&mut app, "pane 1 ");
    app.ask("agent-inbox");
    see(&mut app, "inbox newtab ");
    app.click("inbox newtab");
    see(&mut app, "inbox choose codex ");
    app.click("inbox choose codex");
    see(&mut app, "inbox questionswitch ");
    maybe_save_frame(&mut app, &c.0, "launch-home");
    app.click("inbox questionswitch");
    see(&mut app, "inbox grant questions");
    app.click("inbox reviewswitch");
    see(&mut app, "inbox grant review");
    app.click("inbox choose opencode");
    assert!(!app.scene().contains("inbox grant review"));
    assert!(!app.scene().contains("inbox questionswitch "));
    assert!(!app.scene().contains("inbox grant questions"));
    app.click("inbox choose codex");
    assert!(!app.scene().contains("inbox grant questions"));
    app.ask("resize 348 406");
    maybe_save_frame(&mut app, &c.0, "launch-mini");
    send_key(&mut app, 0x79, 0);
    maybe_save_frame(&mut app, &c.0, "launch-options");
    app.ask("resize 1120 740");
    app.click("inbox questionswitch");
    app.click("inbox reviewswitch");
    see(&mut app, "inbox grant review");
    maybe_save_frame(&mut app, &c.0, "launch-review");
    app.click("inbox starttab");
    see(&mut app, "pane 2 ");
    until(|| c.ok(&["read", "2"]).contains("Interactive client ready"));
    assert!(!app.scene().contains("agent-inbox "));
    let flags = std::fs::read_to_string(c.0.join("launch-options")).unwrap();
    assert!(
        flags.contains("moonship_tab") && flags.contains("codex-question") && flags.contains("--review"),
        "{flags}"
    );
    assert!(!flags.contains("--browser"));
    assert_eq!(
        std::fs::read_to_string(c.0.join("launch-path")).unwrap().trim(),
        project.to_str().unwrap()
    );
    assert_eq!(std::fs::read_to_string(c.0.join("launch-count")).unwrap(), "2\n");
    assert!(c.ok(&["read", "1"]).trim().is_empty());
}

#[test]
fn new_agent_tab_from_a_remote_terminal_never_substitutes_a_local_program() {
    let pair = Pair::new();
    interactive_tools(&pair.here, "claude");
    interactive_tools(&pair.there, "codex");
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    std::fs::write(pair.here.0.join("config/settings"), "theme = light\n").unwrap();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 965 690");
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    let button = "button nav-new-task";
    see(&mut app, button);
    app.right_click(button);
    app.ask("context-choose New Agent Tab…");
    see(&mut app, "inbox choose codex ");
    assert!(!app.scene().contains("inbox choose claude "));
    maybe_save_frame(&mut app, &pair.here.0, "launch-remote");
    send_key(&mut app, 0x24, 0);
    see(&mut app, "pane 2 ");
    until(|| pair.there.ok(&["read", "2"]).contains("Interactive client ready"));
    assert!(!pair.here.0.join("launch-count").exists());
    let flags = std::fs::read_to_string(pair.there.0.join("launch-options")).unwrap();
    assert!(flags.contains("moonship_tab"));
    assert!(!flags.contains("codex-question") && !flags.contains("--browser"));
    assert_eq!(
        std::fs::read_to_string(pair.there.0.join("launch-count")).unwrap(),
        "2\n"
    );
}

#[test]
fn other_clients_can_copy_stdio_setup_and_recheck_before_their_first_launch() {
    let c = Client::new();
    let _ = c.ok(&["open", "--", "cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 756 615");
    see(&mut app, "pane 1 ");
    app.ask("agent-tab");
    see(&mut app, "inbox other ");
    app.click("inbox other");
    see(&mut app, "inbox copymcp ");
    assert!(!app.scene().contains("inbox starttab "));
    app.click("inbox copymcp");
    see(&mut app, "inbox command copied");
    app.click("inbox reviewswitch");
    see(&mut app, "inbox grant review");
    assert!(!app.scene().contains("inbox command copied"));
    app.click("inbox browserswitch");
    see(&mut app, "inbox grant browser");
    app.click("inbox copymcp");
    see(&mut app, "inbox command copied");
    maybe_save_frame(&mut app, &c.0, "launch-mcp");
    interactive_tools(&c, "pi");
    app.click("inbox reloadapps");
    see(&mut app, "inbox choose pi ");
    app.click("inbox choose pi");
    assert!(!app.scene().contains("inbox grant review"));
    assert!(!app.scene().contains("inbox grant browser"));
    app.click("inbox browserswitch");
    see(&mut app, "inbox grant browser");
    app.click("inbox reloadapps");
    see(&mut app, "inbox choose pi ");
    assert!(!app.scene().contains("inbox grant browser"));
    app.ask("resize 320 200");
    send_key(&mut app, 0x30, 0);
    see(&mut app, "inbox starttab ");
    send_key(&mut app, 0x30, 0);
    maybe_save_frame(&mut app, &c.0, "launch-tiny");
    // Opened from the terminal, so one Escape goes back there.
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("agent-inbox "));
    assert!(!c.0.join("launch-count").exists());
}

/// Through the list, Escape goes back to the list. Asked for anywhere
/// else, it goes back there at once.
#[test]
fn escape_from_a_new_task_or_tab_returns_to_where_it_was_asked_for() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]).trim().to_owned();
    background(&c, &parent, "Check the parser");
    let mut app = App::start(&c, &["app", "--control"]);
    see(&mut app, &format!("pane {parent} "));
    for width in [1400, 640] {
        app.ask(&format!("resize {width} 720"));
        for page in ["inbox newtask", "inbox newtab"] {
            app.ask("agent-inbox");
            see(&mut app, "inbox row local ");
            see(&mut app, &format!("{page} "));
            app.click(page);
            assert!(!app.scene().contains("inbox newtask "), "{page} did not open at {width}");
            assert!(app.scene().contains("inbox back "), "{page} at {width}");
            send_key(&mut app, 0x35, 0);
            assert!(app.scene().contains("inbox newtask "), "{page} at {width} skipped the list");
            send_key(&mut app, 0x35, 0);
            assert!(!app.scene().contains("agent-inbox "), "{page} at {width}");
        }
        for page in ["command 73", "agent-tab"] {
            app.ask(page);
            // The list loads meanwhile and must not push the page aside.
            // Only its height may change, with the options of the agent.
            let place = |scene: &str| {
                let write = scene.lines().find(|l| l.starts_with("inbox write "))?;
                write.rsplit_once(' ').map(|(place, _)| place.to_owned())
            };
            let first = place(&app.scene());
            assert_eq!(first.is_some(), page == "command 73");
            for _ in 0..40 {
                let scene = app.scene();
                assert!(scene.contains("agent-inbox "), "{page} at {width}\n{scene}");
                for other in ["inbox row ", "inbox back ", "inbox newtask "] {
                    assert!(!scene.contains(other), "{page} at {width}: {other}\n{scene}");
                }
                assert_eq!(place(&scene), first, "{page} moved at {width}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            send_key(&mut app, 0x35, 0);
            assert!(!app.scene().contains("agent-inbox "), "{page} at {width} stopped at the list");
        }
        // Left unsent, it waits for the next time.
        app.ask("command 73");
        if width == 1400 {
            app.ask("commit Draw the map");
        }
        app.ask("select-all");
        assert_eq!(app.ask("copy").trim(), "ok Draw the map", "at {width}");
        send_key(&mut app, 0x35, 0);
        assert!(!app.scene().contains("agent-inbox "), "a draft at {width} stopped at the list");
    }
    assert!(!c.ok(&["read", &parent]).contains("Draw the map"));
}

#[test]
fn changing_directory_with_the_picker_open_drops_all_choices_before_launch() {
    let c = Client::new();
    interactive_tools(&c, "codex");
    let _ = c.ok(&["open", "--", "sh", "-c", "read -r _; cd \"$HOME\"; exec cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 960 730");
    see(&mut app, "pane 1 ");
    app.ask("agent-tab");
    see(&mut app, "inbox choose codex ");
    app.click("inbox choose codex");
    app.click("inbox browserswitch");
    see(&mut app, "inbox grant browser");
    app.click("inbox reviewswitch");
    see(&mut app, "inbox grant review");
    c.ok(&["write", "1", "\r"]);
    see(&mut app, "inbox stale source");
    assert!(!app.scene().contains("inbox grant review"));
    assert!(!app.scene().contains("inbox grant browser"));
    assert!(!app.scene().contains("inbox starttab "));
    maybe_save_frame(&mut app, &c.0, "launch-stale");
    send_key(&mut app, 0x24, 0);
    assert!(!c.0.join("launch-count").exists());
}

#[test]
fn agents_opened_before_an_empty_snapshot_does_not_adopt_a_later_terminal() {
    empty_inbox(true);
}

#[test]
fn agents_opened_over_a_saved_project_does_not_adopt_a_later_terminal() {
    empty_inbox(false);
}

fn empty_inbox(before_snapshot: bool) {
    let pair = Pair::new();
    let folder = pair.there.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    pair.there.ok(&["projects", "add", folder.to_str().unwrap()]);
    let paused = before_snapshot.then(|| pause_bridge(&pair));
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1160 720");
    if !before_snapshot {
        see(&mut app, "project-row Orbit ");
    }
    see(&mut app, "button nav-agents ");
    app.click("button nav-agents");
    see(&mut app, "agent-inbox ");
    drop(paused);
    see(&mut app, "project-row Orbit ");
    assert!(!app.scene().contains("inbox newtask "));
    pair.there.ok(&["open", "--", "cat"]);
    see(&mut app, "pane 1 ");
    see(&mut app, "folder 1 ");
    let scene = app.scene();
    assert!(scene.contains("agent-inbox "));
    assert!(!scene.contains("inbox newtask "), "{scene}");
    app.click("inbox close");
    app.click("button nav-agents");
    see(&mut app, "inbox newtask ");
}

#[test]
fn opening_agents_before_the_first_snapshot_waits_for_the_selected_remote_project() {
    task_before_first_snapshot(false);
}

#[test]
fn changing_computers_cancels_the_pending_inbox_project() {
    task_before_first_snapshot(true);
}

fn task_before_first_snapshot(switch: bool) {
    let pair = Pair::new();
    for (host, agent) in [(&pair.here, "local-only"), (&pair.there, "studio-review")] {
        let cmd = host.0.join(".config/moonship/agents").join(agent);
        std::fs::create_dir_all(cmd.parent().unwrap()).unwrap();
        std::fs::write(&cmd, "#!/bin/sh\ncat >/dev/null\npwd -P > \"$HOME/launched-in\"\necho 'Reviewed'\n").unwrap();
        std::fs::set_permissions(&cmd, std::fs::Permissions::from_mode(0o700)).unwrap();
        // Both computers have terminal 1 and the same project name.
        let folder = host.0.join("Orbit");
        std::fs::create_dir_all(&folder).unwrap();
        let out = host.command(&["open", "--", "cat"]).current_dir(folder).output().unwrap();
        assert!(out.status.success());
    }
    let paused = pause_bridge(&pair);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1160 720");
    see(&mut app, "button nav-agents ");
    app.click("button nav-agents");
    see(&mut app, "agent-inbox ");
    assert!(!app.scene().contains("inbox newtask "));
    let (selected, other, expected_provider, other_provider) = if switch {
        app.click("inbox close");
        see(&mut app, "machine local ");
        app.click("machine local");
        see(&mut app, "active-computer local ");
        see(&mut app, "pane 1 ");
        app.click("button nav-agents");
        (&pair.here, &pair.there, "local-only", "studio-review")
    } else {
        (&pair.there, &pair.here, "studio-review", "local-only")
    };
    drop(paused);
    see(&mut app, "pane 1 ");
    see(&mut app, "inbox newtask ");
    app.click("inbox newtask");
    see(&mut app, &format!("inbox provider {expected_provider} "));
    assert!(!app.scene().contains(&format!("inbox provider {other_provider} ")));
    app.ask("paste Check the selected folder");
    see(&mut app, "inbox submit ");
    app.click("inbox submit");
    let expected = selected.0.join("Orbit").canonicalize().unwrap();
    until(|| std::fs::read_to_string(selected.0.join("launched-in"))
        .is_ok_and(|path| std::path::Path::new(path.trim()) == expected));
    assert!(!other.0.join("launched-in").exists());
    assert!(other.ok(&["read", "1"]).trim().is_empty());
}

#[test]
fn inline_task_opens_in_selected_project_and_a_stationary_pointer_never_cancels_navigation() {
    let pair = Pair::new();
    for (host, name) in [(&pair.here, "local-only"), (&pair.there, "studio-review")] {
        let program = host.0.join(".config/moonship/agents").join(name);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "#!/bin/sh\ncat >/dev/null\necho 'Studio ready'\n").unwrap();
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let parent = pair.there.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1160 720");
    see(&mut app, "button nav-agents ");
    let (x, y) = app.center_of("button nav-agents");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse move 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {x} {y}"));
    see(&mut app, "inbox newtask ");
    maybe_save_frame(&mut app, &pair.here.0, "first-project");
    app.click("inbox newtask");
    see(&mut app, "inbox provider studio-review ");
    assert!(!app.scene().contains("inbox provider local-only "));
    app.ask("paste Check mobile file navigation");
    see(&mut app, "inbox submit ");
    assert!(app.scene().contains("inbox task separate"));
    assert!(!app.scene().contains("inbox task edits"));
    maybe_save_frame(&mut app, &pair.here.0, "task-studio");
    app.click("inbox back");
    app.click("button nav-agents");
    assert!(!app.scene().contains("agent-inbox "));
    app.ask("command 23");
    see(&mut app, "quit conversations ");
    app.click("quit stay");
    app.click("button nav-new-task");
    see(&mut app, "inbox submit ");
    assert!(app.scene().contains("inbox task draft"));
    app.ask("resize 320 240");
    maybe_save_frame(&mut app, &pair.here.0, "task-studio-mini");
    app.click("inbox submit");
    until(|| pair.there.ok(&["layout"]).contains("tab 2\n"));
    until(|| pair.there.ok(&["read", "2"]).contains("Studio ready"));
    assert!(!pair.here.ok(&["layout"]).contains("tab 2"));
    assert!(pair.there.ok(&["read", parent]).trim().is_empty());
}

#[test]
fn codex_honours_the_configured_model_even_with_a_catalog() {
    let c = Client::new();
    provider(&c);
    c.ok(&["open", "--", "cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 820 620");
    see(&mut app, "pane 1 ");
    see(&mut app, "button nav-new-task");
    app.click("button nav-new-task");
    see(&mut app, "inbox provider codex ");
    app.ask("commit Use my configured model");
    see(&mut app, "inbox pickmodel ");
    see(&mut app, "inbox submit ");
    app.click("inbox submit");
    see(&mut app, "chat 2.answered.1 ");
    let args = std::fs::read_to_string(c.0.join("configured-model-arguments")).unwrap();
    assert!(args.contains("read-only"), "{args}");
    assert!(!args.contains("--model") && !args.contains("model_reasoning_effort"), "{args}");
}

#[test]
fn draft_cannot_change_directories_between_click_and_send() {
    let c = Client::new();
    provider(&c);
    c.ok(&["open", "--", "sh", "-c", "read -r _; cd \"$HOME\"; exec cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1250 812");
    see(&mut app, "pane 1 ");
    app.click("button nav-new-task");
    see(&mut app, "inbox provider codex ");
    see(&mut app, "inbox starter 0 ");
    maybe_save_frame(&mut app, &c.0, "ready-to-ask");
    app.click("inbox starter 0");
    assert!(app.scene().contains("inbox task draft"));
    assert!(!app.scene().contains("inbox task edits"));
    assert!(!app.scene().contains("inbox starter "));
    assert!(!c.ok(&["layout"]).contains("tab 2"));
    maybe_save_frame(&mut app, &c.0, "review-draft");
    see(&mut app, "inbox submit ");
    see(&mut app, "inbox pickmodel ");
    app.click("inbox pickmodel");
    see(&mut app, "inbox pick 1 ");
    maybe_save_frame(&mut app, &c.0, "task-model");
    // The first listed model with effort comes after the CLI default.
    app.click("inbox pick 1");
    see(&mut app, "inbox pickeffort ");
    app.click("inbox pickeffort");
    app.click("inbox pick 0");
    app.click("inbox allowedits");
    assert!(app.scene().contains("inbox task edits"));
    maybe_save_frame(&mut app, &c.0, "task-edits");
    c.ok(&["write", "1", "\r"]);
    see(&mut app, "inbox stale draft");
    assert!(!app.scene().contains("inbox submit "));
    see(&mut app, "inbox copydraft ");
    maybe_save_frame(&mut app, &c.0, "task-stale");
    send_key(&mut app, 0x24, 0);
    assert!(!c.ok(&["layout"]).contains("tab 2"));
}

#[test]
fn delegated_work_has_two_way_links_and_reading_history_never_claims_a_result() {
    let c = Client::new();
    provider(&c);
    let owner = interactive(&c, "pi", "Review project navigation");
    let first = background(&c, &owner, "Review the layout on a phone");
    until(|| {
        c.ok(&["inbox", "--parent", &owner, "--json"])
            .contains("Which platform")
    });
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1250 750");
    see(&mut app, "button nav-agents ");
    app.click("button nav-agents");
    see(&mut app, &format!("inbox row local {owner} "));
    app.click(&format!("inbox row local {owner}"));
    see(&mut app, "inbox related local 2 ");
    app.click("inbox related local 2");
    see(&mut app, "inbox answer ");
    app.ask("commit Tablet");
    maybe_save_frame(&mut app, &c.0, "linked-question");
    app.click(&format!("inbox related local {owner}"));
    maybe_save_frame(&mut app, &c.0, "linked-parent");
    app.click("inbox related local 2");
    see(&mut app, "inbox send ");
    app.click("inbox send");
    until(|| {
        c.ok(&["inbox", "--parent", &owner, "--json"])
            .contains("Tablet layout passed")
    });
    // A received reply follows the exact new receipt, even if sorting moves
    // this conversation below another terminal's questions. The window
    // hears of it after the command line may.
    see(&mut app, "inbox status local 2 Ready");
    see(&mut app, "inbox history ");
    app.click("inbox history");
    see(&mut app, "inbox earlier 1");
    assert!(!app.scene().contains("inbox answer "));
    maybe_save_frame(&mut app, &c.0, "linked-history");
    let pending = c.ok(&["inbox", "--parent", &owner, "--json"]);
    assert!(pending.contains("Tablet layout passed"), "{pending}");
    assert!(!pending.contains(&first));
}

#[test]
fn core_rechecks_the_project_after_submit_even_when_the_sidebar_is_behind() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]).trim().parse::<u32>().unwrap();
    for tab in [0u32, 1] {
        let mut stream = UnixStream::connect(c.0.join("r/core.sock")).unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        // Consult / StartIn as emitted by a stale UI immediately before
        // it sees a directory change. No provider should be invoked.
        let mut payload = vec![40u8];
        for n in [19, tab, parent] {
            payload.extend(n.to_le_bytes());
        }
        let string = |out: &mut Vec<u8>, s: &str| {
            out.extend((s.len() as u32).to_le_bytes());
            out.extend(s.as_bytes());
        };
        string(&mut payload, "codex");
        string(&mut payload, "");
        payload.extend(1u32.to_le_bytes());
        for s in ["Edit a file", "receipt-62", "/previous/project"] {
            string(&mut payload, s);
        }
        payload.extend(0u32.to_le_bytes());
        stream.write_all(&(payload.len() as u32).to_le_bytes()).unwrap();
        stream.write_all(&payload).unwrap();
        let mut header = [0u8; 4];
        stream.read_exact(&mut header).unwrap();
        let len = u32::from_le_bytes(header) as usize;
        assert!((6..1024).contains(&len));
        let mut reply = vec![0; len];
        stream.read_exact(&mut reply).unwrap();
        assert_eq!(reply[0], 4);
        assert!(String::from_utf8_lossy(&reply[5..]).contains("project folder changed"));
        assert!(!c.ok(&["layout"]).contains("tab 2"));
        assert!(!c.ok(&["layout"]).contains("helper "));
    }
}

/// Exercise the exact frame a phone sends, including resubmission when the
/// transport dropped after Core accepted the first copy.
#[test]
fn app_followups_are_human_and_bound_to_the_last_seen_receipt() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let owner = parent.parse::<u32>().unwrap();
    let first = background(&c, parent, "Check our parser");
    until(|| c.ok(&["history", "--json", &first]).contains("28 parsing"));
    let send = |id: &str, opener: u32, task: u32, key: &str| {
        let mut socket = UnixStream::connect(c.0.join("r/core.sock")).unwrap();
        socket
            .set_read_timeout(Some(std::time::Duration::from_secs(4)))
            .unwrap();
        let mut payload = vec![40u8];
        let string = |bytes: &mut Vec<u8>, text: &str| {
            bytes.extend((text.len() as u32).to_le_bytes());
            bytes.extend(text.as_bytes());
        };
        payload.extend(20u32.to_le_bytes());
        payload.extend(opener.to_le_bytes());
        string(&mut payload, id);
        payload.extend(task.to_le_bytes());
        string(&mut payload, "Check another case");
        string(&mut payload, key);
        socket.write_all(&(payload.len() as u32).to_le_bytes()).unwrap();
        socket.write_all(&payload).unwrap();
        let mut header = [0u8; 4];
        socket.read_exact(&mut header).unwrap();
        let mut response = vec![0; u32::from_le_bytes(header) as usize];
        socket.read_exact(&mut response).unwrap();
        response[0] != 4
    };
    assert!(!send(&first, owner + 1, 0, "wrong-owner"));
    assert!(!send(&first, owner, 2, "bad-task"));
    assert!(send(&first, owner, 0, "app-1"));
    assert!(send(&first, owner, 0, "app-1"));
    assert!(!send(&first, owner, 1, "app-1"));
    assert!(!send(&first, owner, 1, "stale"));
    let history = c.ok(&["history", "--json", &first]);
    assert_eq!(history.matches("Check another case").count(), 1, "{history}");
    assert!(history.contains(r#""turn":2,"user":true,"task":false"#), "{history}");
    let waiting = background(&c, parent, "Review the layout");
    until(|| c.ok(&["history", "--json", &waiting]).contains("Which platform"));
    assert!(!send(&waiting, owner, 1, "edit-on-reply"));
}

#[test]
fn quitting_does_not_drop_an_unsent_chat_reply_or_send_keys_behind_the_warning() {
    let c = Client::new();
    provider(&c);
    let id = c.ok(&["open", "--", "cat"]);
    let parent = id.trim();
    let ticket = background(&c, parent, "Review the layout on a phone and a tablet");
    until(|| c.ok(&["inbox", "--parent", parent, "--json"]).contains("Which platform"));
    c.ok(&["focus", "2"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1180 764");
    see(&mut app, "chat 2.reply ");
    app.ask("commit Tablet");
    see(&mut app, "chat 2.draft ");
    app.click("chat 2.terminal");
    see(&mut app, "chat 2.show ");
    for width in [1180, 380, 210] {
        app.ask(&format!("resize {width} 390"));
        app.ask("command 23");
        see(&mut app, "quit stay ");
        app.ask("commit should-not-send");
        app.ask("paste hidden");
        app.ask("command 23");
        let s = app.scene();
        assert!(s.contains("quit conversations "), "{s}");
        let [x, y, w, h] = rect_of(&s, "quit discard ");
        assert!(x >= 0 && y >= 0 && w > 0 && h > 0);
        if width == 1180 {
            app.click("quit stay");
        } else {
            send_key(&mut app, if width == 380 { 0x24 } else { 0x35 }, 0);
        }
        assert!(!app.scene().contains("quit stay "));
    }
    app.ask("resize 1180 764");
    app.click("chat 2.show");
    see(&mut app, "chat 2.draft ");
    app.ask("command 7"); // Close Terminal
    until(|| app.scene().contains("close confirm ") || !c.ok(&["layout"]).contains("tab 2"));
    let close = app.scene();
    assert!(close.contains("close unsent "), "{close}");
    app.click("close cancel");
    see(&mut app, "chat 2.draft ");
    app.click("chat 2.send");
    see(&mut app, "chat 2.answered.2");
    let history = c.ok(&["history", "--json", &ticket]);
    assert!(history.contains("Tablet layout passed"), "{history}");
    for text in ["should-not-send", "hidden"] {
        assert!(!history.contains(text));
        assert!(!c.ok(&["read", parent]).contains(text));
    }
    assert!(!app.scene().contains("chat 2.draft "));
}

#[test]
fn quit_checks_the_file_and_the_unsent_reply_separately() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let ticket = background(&c, parent.trim(), "Review the layout on a phone and a tablet");
    let path = c.0.join("Orbit/notes.txt");
    std::fs::write(&path, "Original").unwrap();
    c.ok(&["focus", "2"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "chat 2.reply ");
    app.ask("commit Tablet");
    see(&mut app, "chat 2.draft ");
    see(&mut app, "explorer-file notes.txt ");
    app.click("explorer-file notes.txt");
    see(&mut app, "files-lines ");
    app.ask("select-all");
    app.ask("commit Write this file");
    app.ask("command 23");
    see(&mut app, "file savethen ");
    assert!(!app.scene().contains("quit discard "));
    app.click("file savethen");
    see(&mut app, "quit conversations ");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "Write this file");
    app.click("quit stay");
    see(&mut app, "chat 2.draft ");
    assert!(!c.ok(&["history", "--json", &ticket]).contains("Tablet"));
    app.click("chat 2.send");
    see(&mut app, "chat 2.answered.2");
    assert!(c.ok(&["history", "--json", &ticket]).contains("Tablet layout passed"));
}

#[test]
fn conversation_tab_keeps_a_draft_behind_the_terminal_and_replies_by_receipt() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let first = background(&c, parent, "Review the layout on a phone and a tablet");
    until(|| {
        c.ok(&["inbox", "--parent", parent, "--json"])
            .contains("Which platform")
    });
    c.ok(&["focus", "2"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1180 764");
    see(&mut app, "chat 2.reply ");
    app.ask("commit Tablet");
    see(&mut app, "chat 2.draft ");
    maybe_save_frame(&mut app, &c.0, "conversation-clarify");
    app.click("chat 2.terminal");
    see(&mut app, "chat 2.show ");
    assert!(!app.scene().contains("chat 2.reply "));
    app.click("chat 2.show");
    see(&mut app, "chat 2.draft ");
    app.click("chat 2.send");
    until(|| {
        c.ok(&["inbox", "--parent", parent, "--json"])
            .contains("Tablet layout passed")
    });
    see(&mut app, "chat 2.answered.2");
    assert!(!app.scene().contains("chat 2.draft "));
    app.ask("commit Check the sidebar too");
    send_key(&mut app, 0x24, 0);
    see(&mut app, "chat 2.answered.3");
    maybe_save_frame(&mut app, &c.0, "conversation-history");
    let history = c.ok(&["history", "--json", &first]);
    assert_eq!(history.matches("Check the sidebar too").count(), 1, "{history}");
    assert!(history.contains(r#""turn":3,"user":true,"task":false"#), "{history}");
    assert!(c.ok(&["read", parent]).trim().is_empty());
    app.ask("resize 380 389");
    see(&mut app, "chat 2.send ");
    maybe_save_frame(&mut app, &c.0, "conversation-narrow");
}

#[test]
fn a_second_device_answering_in_the_same_chat_never_silently_reuses_the_draft() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let first = background(&c, parent, "Review the layout");
    c.ok(&["focus", "2"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1216 790");
    see(&mut app, "chat 2.reply ");
    app.ask("commit Check phone too");
    c.ok(&["reply", "--async", "--parent", parent, &first, "Tablet"]);
    see(&mut app, "chat 2.answered.2");
    see(&mut app, "chat 2.review ");
    send_key(&mut app, 0x24, 0);
    app.click("chat 2.send");
    see(&mut app, "chat 2.draft ");
    app.click("chat 2.find");
    app.ask("commit tablet");
    see(&mut app, "chat 2.matches.2");
    maybe_save_frame(&mut app, &c.0, "conversation-stale");
    app.click("chat 2.close-search");
    let history = c.ok(&["history", "--json", &first]);
    assert!(!history.contains("Check phone too"), "{history}");
    app.click("chat 2.review");
    app.click("chat 2.send");
    see(&mut app, "chat 2.answered.3");
    assert!(c.ok(&["history", "--json", &first]).contains("Check phone too"));
}

#[test]
fn a_running_chat_accepts_queued_work_and_removes_only_the_selected_followup() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let first = background(&c, parent.trim(), "Review the layout. Wait for approval.");
    c.ok(&["focus", "2"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1200 860");
    see(&mut app, "chat 2.running.1");
    app.ask("commit Check the detail pane after that");
    app.click("chat 2.send");
    see(&mut app, "chat 2.queued.2");
    app.click("chat 2.cancel");
    see(&mut app, "chat 2.accept ");
    maybe_save_frame(&mut app, &c.0, "conversation-queue");
    app.click("chat 2.accept");
    see(&mut app, "chat 2.cancelled.2");
    let history = c.ok(&["history", "--json", &first]);
    assert!(
        history.contains("running") && history.contains("cancelled"),
        "{history}"
    );
    std::fs::write(c.0.join("release"), "ok").unwrap();
    see(&mut app, "chat 2.reply ");
}

#[test]
fn resume_a_question_from_another_project_before_ever_opening_the_conversation() {
    let c=Client::new();
    provider(&c);
    let open = |name:&str| {
        let folder=c.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let out=c.command(&["open","--","cat"]).current_dir(folder).output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let parent=open("Orbit");
    let receipt=background(&c,&parent,"Review the layout for the account page");
    until(|| c.ok(&["inbox","--parent",&parent,"--json"]).contains("Which platform"));
    let atlas=open("Atlas");
    c.ok(&["focus",&atlas]);
    let mut app=App::start(&c,&["app","--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "project-terminal 2 ");
    see(&mut app, &format!("pane {atlas} "));
    see(&mut app, "Which platform should I check first?");
    assert!(app.scene().lines().any(|l|l.starts_with("project-terminal 2 ") && l.contains("Review the layout") && l.contains("Which platform")));
    maybe_save_frame(&mut app,&c.0,"resume-atlas");
    app.ask("go-to-terminal");
    app.ask("commit orbit platform");
    see(&mut app,"choice 2 ");
    let s=app.scene();
    assert_eq!(s.lines().filter(|r|r.starts_with("choice ")).count(),1,"{s}");
    maybe_save_frame(&mut app,&c.0,"resume-search");
    send_key(&mut app,0x24,0);
    see(&mut app,"chat 2.reply ");
    app.ask("commit Tablet");
    see(&mut app,"chat 2.draft ");
    app.ask("resize 820 620");
    app.click("project-row Atlas");
    see(&mut app,&format!("pane {atlas} "));
    app.click("project-terminal 2");
    see(&mut app,"chat 2.draft ");
    maybe_save_frame(&mut app,&c.0,"resume-narrow");
    app.click("chat 2.send");
    see(&mut app,"chat 2.answered.2");
    assert!(c.ok(&["history","--json",&receipt]).contains("Tablet layout passed"));
    until(||!app.scene().lines().any(|l| l.starts_with("project-terminal 2 ") && l.contains("Which platform")));
    for id in [atlas,parent]{assert!(c.ok(&["read",&id]).trim().is_empty());}
}
