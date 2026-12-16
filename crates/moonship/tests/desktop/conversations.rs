//! A conversation an agent holds with another, in its own tab. All content
//! is synthetic and the provider is a disposable shell script. No account,
//! API key or AI service needed.
use super::*;
use std::os::unix::fs::PermissionsExt;

fn provider(c: &Client) {
    let bin = c.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let cmd = bin.join("codex");
    std::fs::write(
        &cmd,
        r#"#!/bin/sh
input=$(cat)
case "$input" in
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
