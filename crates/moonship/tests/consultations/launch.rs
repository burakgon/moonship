use super::*;

fn capture(ms: &Moonship, name: &str, options: &[&str]) -> String {
    let script = r#"#!/bin/sh
printf '%s\n' "$@" >"$HOME/args-$MOONSHIP_TERMINAL"
case "$1" in --mcp-config=*) cat "${1#--mcp-config=}" >>"$HOME/args-$MOONSHIP_TERMINAL" ;; esac
printf '%s' "$OPENCODE_CONFIG_CONTENT" >>"$HOME/args-$MOONSHIP_TERMINAL"
printf '\nreview=%s\n' "$MOONSHIP_TAB_REVIEW" >>"$HOME/args-$MOONSHIP_TERMINAL"
printf '%s' "$MOONSHIP_GUIDE" >>"$HOME/args-$MOONSHIP_TERMINAL"
echo CONNECTED
read -r _
"#;
    std::fs::write(ms.dir.join("bin").join(name), script).unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin").join(name));
    let mut args = vec!["sh", "-c", r#"exec "$MOONSHIP_EXE" agent "$@""#, "sh", name];
    args.extend_from_slice(options);
    let id = ms.open(&args);
    ms.wait_for_screen(&id, |s| s.contains(&"CONNECTED"));
    std::fs::read_to_string(ms.dir.join("home").join(format!("args-{id}"))).unwrap()
}

#[test]
fn bring_tools_to_the_agent_without_a_global_config_or_a_shell_interpreter() {
    let ms = Moonship::with_agents();
    for (name, flag) in [
        ("claude", "--mcp-config="),
        ("codex", "mcp_servers."),
        ("pi", "--extension"),
        ("opencode", "--standalone"),
    ] {
        let body = capture(&ms, name, &["--", "message; touch INJECTED $(false)"]);
        assert!(
            body.contains(flag) && body.contains("moonship capabilities --json"),
            "{name}: {body}"
        );
        assert!(body.contains("message; touch INJECTED $(false)"), "{body}");
        assert!(
            !body.contains("--browser")
                && !body.contains("--review")
                && !body.contains("review=1")
                && !body.contains("moonship-question")
                && !body.contains("hook codex-question")
        );
        assert!(
            !body.contains("skip-permissions")
                && !body.contains("approval_policy")
                && !body.contains("--auto")
        );
        for path in [
            "home/.claude",
            "home/.codex",
            "home/.pi",
            "home/.agents",
            "home/.config/opencode",
            "home/INJECTED",
            "INJECTED",
        ] {
            assert!(!ms.dir.join(path).exists(), "{path}");
        }
    }
}

#[test]
fn tools_for_one_tab_do_not_silently_subscribe_to_all_questions() {
    let ms = Moonship::with_agents();
    let mcp = capture(&ms, "codex", &["--browser"]);
    assert!(
        mcp.contains("--browser")
            && mcp.contains("MOONSHIP_RUNTIME_DIR")
            && !mcp.contains("PostToolUse"),
        "{mcp}"
    );
    let next = capture(&ms, "codex", &["--questions"]);
    assert!(
        next.contains("PostToolUse")
            && next.contains("UserPromptSubmit")
            && !next.contains("--browser"),
        "{next}"
    );
    let third = capture(&ms, "claude", &["--questions", "--browser"]);
    assert!(
        third.contains("AskUserQuestion")
            && third.contains("PostToolUseFailure")
            && third.contains("--browser"),
        "{third}"
    );
    assert!(!ms.dir.join("home/.codex/hooks.json").exists());
    assert!(!ms.dir.join("home/.claude/settings.json").exists());
}

#[test]
fn invalid_launch_and_a_spoofed_terminal_fail_before_running_any_provider() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        "#!/bin/sh\necho ran >>\"$HOME/ran\"\n",
    )
    .unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let other = ms.open(&["sleep", "60"]);
    for args in [
        &["agent", "codex"][..],
        &["agent", "codex", "--unknown"],
        &["agent", "../../other"],
        &["agent", "codex", "--browser", "--browser"],
    ] {
        assert!(
            !ms.command(args)
                .env("MOONSHIP_TERMINAL", &other)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    assert!(!ms.dir.join("home/ran").exists());
}

#[test]
fn new_tab_retries_after_handoff_keep_the_original_project_and_authority() {
    retry_tab(false)
}

#[test]
fn shared_folder_agent_tab_keeps_its_workspace_and_authority() {
    retry_tab(true)
}

fn retry_tab(shared: bool) {
    use std::{io::Write, os::unix::net::UnixStream};
    let ms = Moonship::with_agents();
    let work = ms.dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let work = work.canonicalize().unwrap();
    let folder = work.to_str().unwrap();
    let cmd = ms
        .command(&["open", "--", "cat"])
        .current_dir(&work)
        .output()
        .unwrap();
    assert!(cmd.status.success());
    let id = String::from_utf8(cmd.stdout)
        .unwrap()
        .trim()
        .parse::<u32>()
        .unwrap();
    let id = if shared {
        let list = ms.ok(&["projects", "list"]);
        let main = list.split_once(r#""id":""#).unwrap().1.split('"').next().unwrap();
        let created = ms.ok(&["projects", "share", main, "Review"]);
        assert!(created.contains(r#""terminal":2"#));
        2
    } else {
        id
    };
    let call = |folder: &str, agent: &str, opts: u32, key: &str| {
        let mut body = vec![54u8];
        let text = |v: &mut Vec<u8>, s: &str| {
            v.extend((s.len() as u32).to_le_bytes());
            v.extend(s.as_bytes())
        };
        body.extend(id.to_le_bytes());
        text(&mut body, folder);
        text(&mut body, agent);
        body.extend(opts.to_le_bytes());
        text(&mut body, key);
        let mut client = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
        client
            .set_read_timeout(Some(std::time::Duration::from_secs(3)))
            .unwrap();
        client
            .write_all(&(body.len() as u32).to_le_bytes())
            .unwrap();
        client.write_all(&body).unwrap();
        read_frame(&mut client)
    };
    std::fs::write(
        ms.dir.join("bin/codex"),
        r#"#!/bin/sh
pwd > "$HOME/started-here"
printf '%s\n' "$@" > "$HOME/options"
echo launched >> "$HOME/launched"
echo OPENED
read -r _
"#,
    )
    .unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    ms.wait_for_screen(&id.to_string(), |_| true);
    let key = "aabbccddeeff00112233445566778899";
    let another = "bbbbccddeeff00112233445566778899";
    for input in [
        call(folder, "codex", 8, key),
        call("/tmp", "codex", 0, key),
        call(folder, "sh", 0, key),
        call(folder, "codex", 0, "wrong"),
    ] {
        assert_eq!(input.0, 4);
    }
    let opened = call(folder, "codex", 4, key);
    assert_eq!(opened.0, 1, "{}", String::from_utf8_lossy(&opened.1));
    let tab = u32::from_le_bytes(opened.1.as_slice().try_into().unwrap()).to_string();
    ms.wait_for_screen(&tab, |s| s.contains(&"OPENED"));
    if shared {
        let list = ms.ok(&["projects", "list"]);
        let review = list.split_once(r#""name":"Review""#).unwrap().1;
        assert!(review.contains(r#""terminals":[2,3]"#), "{list}");
    }
    assert_eq!(
        std::fs::read_to_string(ms.dir.join("home/started-here"))
            .unwrap()
            .trim(),
        folder
    );
    assert!(
        std::fs::read_to_string(ms.dir.join("home/options"))
            .unwrap()
            .contains("--review")
    );
    assert_eq!(call(folder, "codex", 4, key), opened);
    assert_eq!(call(folder, "codex", 0, key).0, 4);
    assert_eq!(call(folder, "codex", 1, key).0, 4);
    assert_eq!(call(folder, "pi", 0, key).0, 4);
    ms.ok(&["handoff"]);
    assert_eq!(call(folder, "codex", 4, key), opened);
    assert_eq!(
        std::fs::read_to_string(ms.dir.join("home/launched")).unwrap(),
        "launched\n"
    );
    ms.ok(&["close", &tab]);
    assert_eq!(call(folder, "codex", 4, key).0, 4);
    ms.ok(&["close", &id.to_string()]);
    assert_eq!(call(folder, "codex", 0, another).0, 4);
}

#[test]
fn review_switch_is_scoped_to_one_agent_tab_for_every_adapter() {
    let ms = Moonship::with_agents();
    for name in ["claude", "codex", "opencode", "pi"] {
        let body = capture(&ms, name, &["--review"]);
        if name == "pi" {
            assert!(body.contains("review=1"), "{body}");
        } else {
            assert!(body.contains(r#""mcp","--review""#), "{body}");
        }
        assert!(!body.contains("--browser") && !body.contains("moonship-question"));
        let clean = capture(&ms, name, &[]);
        assert!(!clean.contains("--review") && !clean.contains("review=1"));
    }
}
