//! A tracked delegation stays addressable independently of its placement.
//! A caller can wait for any answer without polling or consuming it.
use super::*;

#[test]
fn shared_folder_separate_conversation_inherits_its_openers_workspace() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        "#!/bin/sh\ncat >/dev/null\necho 'received'\n",
    ).unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let main = ms.ok(&["projects", "add", ms.dir.to_str().unwrap()]);
    let id = main.split_once(r#""id":""#).unwrap().1.split('"').next().unwrap();
    ms.ok(&["projects", "open", id]);
    ms.ok(&["projects", "share", id, "Shared notes"]);
    let result = ms.command(&["assign", "--tab", "--parent", "2", "--async", "--key", "assign-8", "codex", "Read notes."])
        .current_dir(ms.dir.canonicalize().unwrap())
        .output().unwrap();
    assert!(result.status.success(), "{result:?}");
    let list = ms.ok(&["projects", "list"]);
    let (original, notes) = list.split_once(r#""name":"Shared notes""#).unwrap();
    assert!(original.contains(r#""terminals":[1]"#) && notes.contains(r#""terminals":[2,3]"#), "{list}");
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["projects", "list"]), list);
}

/// An agent writes its question to a file in a scratch folder and asks from
/// there. That folder is no project: the tab stands beside the agent's own.
/// A folder of something else in the list is that one's, and what a person
/// runs in a folder still adds it.
#[test]
fn what_an_agent_opens_in_a_tab_stands_beside_it_wherever_its_shell_is() {
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/codex"), "#!/bin/sh\ncat >/dev/null\necho 'received'\n").unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let dir = ms.dir.canonicalize().unwrap();
    let [orbit, notes, scratch, plain] = ["orbit", "notes", "scratch/critics", "plain"].map(|name| {
        std::fs::create_dir_all(dir.join(name)).unwrap();
        dir.join(name)
    });
    let git = |args: &[&str]| {
        let done = Command::new("git").arg("-C").arg(&orbit).args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"]).args(args).output().unwrap();
        assert!(done.status.success(), "{done:?}");
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "Begin"]);
    git(&["worktree", "add", "-q", "../faster"]);
    for folder in [&orbit, &notes] {
        ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    // The Terminals of the row of this folder, or None where the list has none.
    let of = |name: &str| {
        let list = ms.ok(&["projects", "list"]);
        let (_, row) = list.split_once(&format!(r#""folder":"{}","git""#, dir.join(name).display()))?;
        let (_, terminals) = row.split_once(r#""terminals":["#).unwrap();
        Some(terminals.split(']').next().unwrap().to_owned())
    };
    let open = |folder: &std::path::Path, script: &str| {
        let opened = ms.command(&["open", "--", "sh", "-c", script]).current_dir(folder).output().unwrap();
        assert!(opened.status.success(), "{opened:?}");
        String::from_utf8(opened.stdout).unwrap().trim().to_owned()
    };
    let agent = open(&orbit, r#"printf '\033]7501;state=working:app=test-agent\007'; while read -r line; do eval "$line"; done"#);
    let deadline = patience();
    while !ms.ok(&["status"]).starts_with(&format!("{agent}\t")) {
        assert!(Instant::now() < deadline, "the Agent never reported");
        std::thread::sleep(Duration::from_millis(10));
    }
    let ask = |folder: &std::path::Path, key: &str| {
        let asked = ms.command(&["ask", "--tab", "--parent", &agent, "--async", "--key", key, "codex", "Read notes."]).current_dir(folder).output().unwrap();
        assert!(asked.status.success(), "{asked:?}");
    };
    ask(&scratch, "scratch");
    assert_eq!((of("orbit"), of("scratch/critics")), (Some("1,2".into()), None));
    ask(&notes, "notes");
    assert_eq!((of("orbit"), of("notes")), (Some("1,2".into()), Some("3".into())));
    // Its worktree is a row of that project, which no other project is.
    ask(&dir.join("faster"), "worktree");
    assert_eq!((of("orbit"), of("faster")), (Some("1,2".into()), Some("4".into())));

    // The same for a program of its own that it opens in a tab.
    let tab = |shell: &str, folder: &std::path::Path, id: &str| {
        ms.ok(&["write", shell, &format!("cd '{}' && moonship open --tab -- cat\r", folder.display())]);
        ms.wait_for_screen(shell, |rows| rows.iter().any(|row| row.trim() == id));
    };
    tab(&agent, &scratch, "5");
    assert_eq!((of("orbit"), of("scratch/critics")), (Some("1,2,5".into()), None));
    assert!(ms.ok(&["layout"]).contains("tab 5\n"));
    let shell = open(&orbit, "exec sh -i");
    assert_eq!(shell, "6");
    tab(&shell, &plain, "7");
    assert_eq!((of("orbit"), of("plain")), (Some("1,2,5,6".into()), Some("7".into())));
}

#[test]
fn a_delegated_tab_returns_to_its_opener_without_changing_focus_or_running_twice() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        "#!/bin/sh\ncat >/dev/null\necho run >>\"$HOME/count\"\necho 'verified result'\n",
    )
    .unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let parent = open_agent(&ms);
    let other = ms.open(&["sleep", "120"]);
    ms.ok(&["focus", &other]);
    let call = [
        "assign",
        "--tab",
        "--parent",
        &parent,
        "--async",
        "--key",
        "mobile-1",
        "codex",
        "Check the new tab.",
    ];
    let id = ms.ok(&call).trim().to_owned();
    assert_eq!(ms.ok(&call).trim(), id);
    let history = ms.ok(&["history", &id, "--json"]);
    let target = history
        .split(r#""terminal":"#)
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap();
    let layout = ms.ok(&["layout"]);
    assert!(
        layout.contains(&format!("tab {target}\n")) && !layout.contains("helper "),
        "{layout}"
    );
    assert!(layout.contains(&format!("focus {other}\n")), "{layout}");
    let inbox = ms.ok(&["inbox", "--parent", &parent, "--wait", "60", "--json"]);
    assert!(
        inbox.contains(&id) && inbox.contains("verified result"),
        "{inbox}"
    );
    assert!(
        ms.ok(&["inbox", "--parent", &parent, "--json"])
            .contains(&id)
    );
    assert_eq!(ms.ok(&["inbox", "--parent", &other, "--json"]), "[]\n");
    ms.ok(&["rename", target, "Review"]);
    assert_eq!(ms.ok(&["answer", &id]), "verified result\n");
    assert_eq!(ms.ok(&["inbox", "--parent", &parent, "--json"]), "[]\n");
    assert_eq!(
        std::fs::read_to_string(ms.dir.join("home/count")).unwrap(),
        "run\n"
    );
    assert!(
        !ms.run(&[
            "ask",
            "--tab",
            "--parent",
            &parent,
            &format!("@{target}"),
            "Another tab?"
        ])
        .status
        .success()
    );
    assert!(
        !ms.run(&[
            "ask",
            "--parent",
            &other,
            &format!("@{target}"),
            "Not yours"
        ])
        .status
        .success()
    );
    assert_eq!(
        ms.ok(&["ask", "--parent", &parent, &format!("@{target}"), "Confirm"]),
        "verified result\n"
    );
}

#[test]
fn an_inbox_wait_wakes_on_an_answer_in_another_window_without_consuming_it() {
    let (ms, parent, id, _) = delayed();
    let mut listeners = (0..2)
        .map(|_| {
            ms.command(&["inbox", "--wait", "60", "--parent", &parent, "--json"])
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect::<Vec<_>>();
    std::thread::sleep(std::time::Duration::from_millis(160));
    for listener in &mut listeners {
        assert!(listener.try_wait().unwrap().is_none());
    }
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    for child in listeners {
        let result = child.wait_with_output().unwrap();
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(
            result.status.success() && text.contains(&id) && text.contains(r#""answer":"one""#),
            "{text}"
        );
    }
    assert_eq!(ms.ok(&["answer", &id]), "one\n");
    let before = std::time::Instant::now();
    assert_eq!(
        ms.ok(&["inbox", "--wait", "1", "--parent", &parent, "--json"]),
        "[]\n"
    );
    assert!(before.elapsed() >= std::time::Duration::from_millis(880));
}

#[test]
fn a_waiting_opener_hears_a_question_and_a_follow_up_with_a_new_receipt() {
    let (ms, parent, first, helper) = clarification();
    let inbox = ms.ok(&["inbox", "--parent", &parent, "--wait", "60", "--json"]);
    assert!(
        inbox.contains(&first) && inbox.contains("Which file?"),
        "{inbox}"
    );
    ms.ok(&["focus", &helper]);
    assert_eq!(ms.ok(&["inbox", "--parent", &parent, "--json"]), inbox);
    let reply = ms.ok(&[
        "reply", "--async", "--parent", &parent, "--key", "answer1", &first, "lib.rs",
    ]);
    assert_ne!(reply.trim(), first);
    assert!(
        !ms.run(&["reply", "--parent", &parent, &first, "Different answer"])
            .status
            .success()
    );
    let ready = ms.ok(&["inbox", "--parent", &parent, "--wait", "60", "--json"]);
    assert!(
        ready.contains(reply.trim())
            && ready.contains("Reviewed lib.rs")
            && !ready.contains(&first),
        "{ready}"
    );
    assert_eq!(ms.ok(&["answer", reply.trim()]), "Reviewed lib.rs\n");
}

#[test]
fn a_wait_survives_a_core_update_and_also_wakes_when_a_helper_exits() {
    let (ms, parent, id, helper) = delayed();
    let mut child = ms
        .command(&["inbox", "--parent", &parent, "--wait", "60", "--json"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    ms.install_update();
    ms.ok(&["handoff"]);
    std::thread::sleep(std::time::Duration::from_millis(120));
    assert!(child.try_wait().unwrap().is_none());
    let start = Instant::now();
    ms.ok(&["close", &helper]);
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.status.success() && text.contains(&id) && text.contains("cancelled"),
        "{text}"
    );
    // Not at the end of its own time.
    assert!(start.elapsed() < std::time::Duration::from_secs(30), "{:?}", start.elapsed());
}

#[test]
fn only_the_opener_can_wait_and_waiting_does_not_start_a_second_task() {
    let (ms, parent, _, _) = delayed();
    let script = format!(
        r#"moonship inbox --parent {parent} --wait 1 >/dev/null && exit 1; echo "own inbox"; exit 0"#
    );
    let other = ms.open(&["sh", "-c", &script]);
    assert_eq!(ms.exit_code(&other), Some(0));
    let mut child = ms
        .command(&["inbox", "--parent", &parent, "--wait", "10"])
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(75));
    assert!(child.try_wait().unwrap().is_none());
    ms.ok(&["close", &parent]);
    let out = child.wait_with_output().unwrap();
    assert!(
        !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("opening Terminal")
    );
}
