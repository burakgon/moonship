use super::*;

#[test]
fn any_ordinary_program_can_flag_concurrent_questions_and_resolve_them_in_place() {
    let ms = Moonship::with_agents();
    let id = ms.open(&[
        "sh",
        "-c",
        r#"
        set -e
        printf '\033]7501;state=working:app=other\007'
        signal() { "$MOONSHIP_EXE" signal "$@"; }
        signal open first 2
        signal open second
        signal open second
        echo waiting
        read -r _
        signal resolve first 2
        signal resolve first 2
        signal open first 2
        echo partial
        read -r _
        signal resolve first
        signal resolve second
        signal open second
        echo finished
        read -r _
    "#,
    ]);
    ms.wait_for_screen(&id, |s| s.contains(&"waiting"));
    let before = ms.ok(&["agents", "--json"]);
    assert!(
        before.contains(r#""openAsyncQuestions":3"#) && before.contains(r#""status":"working""#),
        "{before}"
    );
    assert!(!before.contains("first"));
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["agents", "--json"]), before);
    let other = ms.open(&[
        "sh",
        "-c",
        &format!(
            r#"MOONSHIP_TERMINAL={id} "$MOONSHIP_EXE" signal resolve first && exit 55; exit 0"#
        ),
    ]);
    assert_eq!(ms.exit_code(&other), Some(0));
    assert_eq!(ms.ok(&["agents", "--json"]), before);
    ms.ok(&["write", &id, "\n"]);
    ms.wait_for_screen(&id, |s| s.contains(&"partial"));
    assert!(
        ms.ok(&["agents", "--json"])
            .contains(r#""openAsyncQuestions":2"#)
    );
    ms.ok(&["write", &id, "\n"]);
    ms.wait_for_screen(&id, |s| s.contains(&"finished"));
    assert!(
        ms.ok(&["agents", "--json"])
            .contains(r#""openAsyncQuestions":0"#)
    );
}

#[test]
fn a_program_without_a_status_protocol_can_ask_but_not_spoof_another_terminal() {
    let ms = Moonship::with_agents();
    for invalid in [
        &["signal", "open", "a", "0"],
        &["signal", "open", "a", "129"],
        &["signal", "resolve", "a", "0"],
        &["signal", "open", "a b", "1"],
    ] {
        assert!(!ms.run(invalid).status.success());
    }
    let id = ms.open(&[
        "sh",
        "-c",
        r#""$MOONSHIP_EXE" signal open q1 && echo waiting; read -r _"#,
    ]);
    ms.wait_for_screen(&id, |s| s.contains(&"waiting"));
    assert!(
        !ms.command(&["signal", "resolve", "q1"])
            .env("MOONSHIP_TERMINAL", &id)
            .output()
            .unwrap()
            .status
            .success()
    );
    let live = ms.ok(&["agents", "--json"]);
    assert!(
        live.contains(r#""kind":"question","openAsyncQuestions":1"#),
        "{live}"
    );
    ms.ok(&["write", &id, "\n"]);
    assert_eq!(ms.exit_code(&id), Some(0));
    assert!(ms.ok(&["agents", "--json"]).contains(r#""live":[]"#));
}

#[test]
fn integration_setup_is_explicit_and_preserves_other_event_handlers() {
    let ms = Moonship::with_agents();
    for (name, folder, file) in [
        ("codex", ".codex", "hooks.json"),
        ("claude", ".claude", "settings.json"),
    ] {
        let path = ms.dir.join("home").join(folder).join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = r#"{"hooks":{"PostToolUse":[{"matcher":"Write","hooks":[{"type":"command","command":"check"}]}]},"custom":true}"#;
        std::fs::write(&path, original).unwrap();
        ms.ok(&["questions", name]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        ms.ok(&["questions", "enable", name]);
        let installed = std::fs::read_to_string(&path).unwrap();
        assert!(
            installed.contains(&format!("hook {name}-question")) && installed.contains("check")
        );
        assert_eq!(installed.contains("UserPromptSubmit"), name == "codex");
        ms.ok(&["questions", "enable", name]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), installed);
        ms.ok(&["questions", "disable", name]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        std::fs::write(&path, "{bad settings").unwrap();
        assert!(!ms.run(&["questions", "enable", name]).status.success());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{bad settings");
    }
}

#[test]
fn a_status_update_from_one_agent_cannot_resolve_another_agents_questions() {
    let ms = Moonship::with_agents();
    let id = ms.open(&[
        "sh",
        "-c",
        r#"
    set -e
    "$MOONSHIP_EXE" signal open f1
    printf '\033]7501;state=done:app=other\007'
    echo ready
    read -r _
    "$MOONSHIP_EXE" signal resolve f1
    echo cleared
    read -r _
    "#,
    ]);
    ms.wait_for_screen(&id, |s| s.contains(&"ready"));
    let live = ms.ok(&["agents", "--json"]);
    assert!(live.contains(r#""openAsyncQuestions":1"#), "{live}");
    ms.ok(&["write", &id, "\n"]);
    ms.wait_for_screen(&id, |s| s.contains(&"cleared"));
    assert!(
        ms.ok(&["agents", "--json"])
            .contains(r#""openAsyncQuestions":0"#)
    );
}
