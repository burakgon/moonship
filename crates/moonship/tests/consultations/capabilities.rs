use super::*;

#[test]
fn discover_works_offline_and_never_executes_programs_or_opens_a_terminal() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        "#!/bin/sh\necho ran >>\"$HOME/ran\"\n",
    )
    .unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let response = ms.ok(&["capabilities", "--json"]);
    for field in [
        r#""schemaVersion":1"#,
        r#""core":"stopped""#,
        r#""terminal":null"#,
        r#""name":"codex","availability":"available""#,
        r#""topic":"browser""#,
        r#""topic":"agents""#,
        r#""topic":"signals""#,
        r#""topic":"review""#,
        r#""topic":"terminals""#,
        r#""topic":"layout""#,
    ] {
        assert!(response.contains(field), "{field}: {response}");
    }
    assert!(!response.contains(&ms.dir.to_string_lossy().to_string()));
    assert!(!ms.dir.join("home/ran").exists());
    assert!(!ms.dir.join("run/core.pid").exists());
    let topic = ms.ok(&["tools", "browser", "--json"]);
    assert!(
        topic.contains("browser snapshot")
            && topic.contains("browser picked")
            && !topic.contains("assign --")
    );
    assert!(!ms.run(&["capabilities", "unknown"]).status.success());
}

#[test]
fn a_verified_caller_gets_target_specific_guidance_and_no_private_text() {
    let ms = Moonship::with_agents();
    let id = ms.open(&[
        "sh",
        "-c",
        r#"set -e
         echo PRIVATE_CONTENT
         printf '\033]7501;state=working:app=other\007'
         "$MOONSHIP_EXE" capabilities --json > "$HOME/reply"
         echo ready
         read -r _
    "#,
    ]);
    ms.wait_for_screen(&id, |s| s.contains(&"ready"));
    let response = std::fs::read_to_string(ms.dir.join("home/reply")).unwrap();
    for field in [
        format!(r#""terminal":{id}"#),
        r#""core":"ready""#.to_owned(),
        r#""role":"terminal""#.to_owned(),
        r#""canSignal":true"#.to_owned(),
        r#""canAsk":true"#.to_owned(),
    ] {
        assert!(response.contains(&field), "{field}: {response}");
    }
    assert!(!response.contains("PRIVATE_CONTENT"));
    let response = ms
        .command(&["capabilities", "--json"])
        .env("MOONSHIP_TERMINAL", &id)
        .output()
        .unwrap();
    assert!(response.status.success());
    let response = String::from_utf8(response.stdout).unwrap();
    assert!(
        response.contains(r#""terminal":null"#)
            && response.contains(r#""canSignal":false"#)
            && response.contains(r#""canAsk":false"#),
        "{response}"
    );
    let plain = ms.ok(&["capabilities", "agents"]);
    assert!(
        plain.contains("moonship inbox") && plain.contains("--tab") && plain.contains("--parent")
    );
}

#[test]
fn provider_setup_is_reported_separately_from_executables_and_cannot_grant_a_task() {
    let ms = Moonship::with_agents();
    std::fs::create_dir_all(ms.dir.join("home/.claude")).unwrap();
    ms.ok(&["questions", "enable", "claude"]);
    let response = ms.ok(&["capabilities", "signals", "--json"]);
    assert!(response.contains(r#""name":"claude","availability":"available","adapter":"built-in","skill":false,"questionHooks":true"#),"{response}");
    assert!(!response.contains("claude-question") && !response.contains("/home/"));
    assert!(response.contains("signal resolve") && response.contains("OSC 7501"));
}

#[test]
fn an_advice_only_turn_cannot_advertise_edits_or_control_of_interactive_input() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
        cat >/dev/null
        moonship capabilities --json >"$HOME/seen"
        echo ok
    "#,
    )
    .unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let parent = open_agent(&ms);
    for (cmd, role, edits) in [("ask", "advisor", false), ("assign", "task", true)] {
        ms.ok(&[cmd, "--parent", &parent, "codex", "test"]);
        let s = std::fs::read_to_string(ms.dir.join("home/seen")).unwrap();
        assert!(
            s.contains(&format!(
                r#""role":"{role}","canAsk":true,"canAssign":{edits},"canSignal":false"#
            )),
            "{s}"
        );
        assert!(!s.contains("HOME/") && !s.contains("PRIVATE_CONTENT"));
    }
}
