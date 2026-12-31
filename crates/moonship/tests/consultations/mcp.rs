//! The stdio client runs in a real PTY, but never receives raw terminal output.
use super::*;

const INIT: &str = r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
const TOOLS: &str = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;

fn open_client(ms: &Moonship, script: &str) -> String {
    let id = ms.open(&[
        "sh",
        "-c",
        &format!(
            r#"set -e
        echo NOT_IN_THE_TOOL_RESULT
        {script}
        echo READY
        read -r _
    "#
        ),
    ]);
    ms.wait_for_screen(&id, |s| s.contains(&"READY"));
    id
}

fn request(id: u32, tool: &str, args: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"moonship_{tool}","arguments":{args}}}}}"#
    )
}

fn send(ms: &Moonship, file: &str, messages: &[&str]) -> (String, Vec<String>) {
    let script = format!(
        r#""$MOONSHIP_EXE" mcp --stdio > "$HOME/{file}" <<'END'
{INIT}
{}
END"#,
        messages.join("\n")
    );
    let id = open_client(ms, &script);
    let replies = std::fs::read_to_string(ms.dir.join("home").join(file)).unwrap();
    assert!(!replies.contains("NOT_IN_THE_TOOL_RESULT"));
    assert_eq!(replies.lines().count(), messages.len() + 1, "{replies}");
    (id, replies.lines().skip(1).map(str::to_owned).collect())
}

#[test]
fn a_forged_environment_has_only_discovery_and_cannot_list_another_agents_inbox() {
    use std::io::Write;
    let ms = Moonship::with_agents();
    let owner = ms.open(&["sleep", "600"]);
    let mut process = ms
        .command(&["mcp"])
        .env("MOONSHIP_TERMINAL", &owner)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        process.stdin.take().unwrap(),
        "{INIT}\n{TOOLS}\n{}\n{}",
        request(2, "inbox", "{}"),
        request(3, "capabilities", r#"{"topic":"agents"}"#)
    )
    .unwrap();
    let output = process.wait_with_output().unwrap();
    assert!(output.status.success());
    let result = String::from_utf8(output.stdout).unwrap();
    let rows: Vec<_> = result.lines().collect();
    assert_eq!(rows.len(), 4);
    assert!(rows[1].contains("moonship_capabilities") && !rows[1].contains("moonship_inbox"));
    assert!(rows[2].contains(r#""code":-32602"#));
    assert!(rows[3].contains(r#""terminal":null"#));
}

#[test]
fn an_agent_is_given_the_devices_where_a_kit_for_them_is_there() {
    let ms = Moonship::with_agents();
    let kit = ms.dir.join("home/sdk/emulator");
    std::fs::create_dir_all(&kit).unwrap();
    std::fs::write(kit.join("emulator"), "").unwrap();
    let script = format!(
        r#"ANDROID_HOME="$HOME/sdk" "$MOONSHIP_EXE" mcp --stdio > "$HOME/devices" <<'END'
{INIT}
{TOOLS}
{}
{}
END"#,
        request(2, "device_act", r#"{"action":"dance"}"#),
        request(3, "device_act", r#"{"action":"tap","words":"Sign in"}"#),
    );
    open_client(&ms, &script);
    let replies = std::fs::read_to_string(ms.dir.join("home/devices")).unwrap();
    let rows: Vec<_> = replies.lines().skip(1).collect();
    for tool in ["list", "screen", "picture", "act"] {
        assert!(rows[0].contains(&format!(r#""name":"moonship_device_{tool}""#)), "{tool}: {}", rows[0]);
    }
    assert!(rows[1].contains("Invalid action") && rows[2].contains("Invalid words"), "{replies}");
}

#[test]
fn the_same_call_starts_one_visible_helper_and_only_its_opener_can_collect_the_result() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        "#!/bin/sh\ncat >/dev/null\necho run >>\"$HOME/count\"\necho 'verified result'\n",
    )
    .unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let args = r#"{"agent":"codex","message":"Check the result.","key":"mcp-test"}"#;
    let calls = [request(2, "ask", args), request(3, "ask", args)];
    let (parent, rows) = send(
        &ms,
        "calls",
        &[
            TOOLS,
            &calls[0],
            &calls[1],
            &request(4, "signal", r#"{"action":"open","key":"a-1","item":2}"#),
            &request(5, "signal", r#"{"action":"resolve","key":"a-1"}"#),
        ],
    );
    for tool in [
        "moonship_capabilities",
        "moonship_agents",
        "moonship_ask",
        "moonship_assign",
        "moonship_inbox",
        "moonship_reply",
        "moonship_collect",
        "moonship_signal",
    ] {
        assert!(rows[0].contains(tool), "{tool}");
    }
    // An agent reads and makes issues with GitHub's own command.
    assert!(!rows[0].contains("issue"), "{}", rows[0]);
    for row in &rows[1..] {
        assert!(row.contains(r#""isError":false"#), "{row}");
    }
    let receipt = rows[1]
        .split(r#""id":""#)
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert_eq!(receipt.len(), 32);
    assert!(rows[2].contains(receipt));
    let inbox = ms.ok(&["inbox", "--parent", &parent, "--wait", "5", "--json"]);
    assert!(
        inbox.contains(receipt) && inbox.contains("verified result"),
        "{inbox}"
    );
    assert_eq!(
        std::fs::read_to_string(ms.dir.join("home/count")).unwrap(),
        "run\n"
    );
    let layout = ms.ok(&["layout"]);
    assert_eq!(layout.matches("helper ").count(), 1, "{layout}");
    let arg = format!(r#"{{"id":"{receipt}"}}"#);
    let (_, other) = send(
        &ms,
        "other",
        &[
            &request(1, "inbox", "{}"),
            &request(2, "result", &arg),
            &request(3, "collect", &arg),
            &request(4, "cancel", &arg),
            &request(5, "agents", "{}"),
        ],
    );
    for row in &other {
        assert!(
            !row.contains("verified result") && !row.contains(receipt),
            "{row}"
        );
    }
    for row in &other[1..4] {
        assert!(row.contains(r#""isError":true"#), "{row}");
    }
    assert!(
        ms.ok(&["inbox", "--parent", &parent, "--json"])
            .contains(receipt)
    );
}

#[test]
fn invalid_mcp_arguments_never_create_a_task_or_enter_the_terminal() {
    let ms = Moonship::with_agents();
    let (parent, rows) = send(
        &ms,
        "invalid",
        &[
            &request(
                1,
                "ask",
                r#"{"agent":"codex","message":"x","key":"a","parent":1}"#,
            ),
            &request(
                2,
                "ask",
                r#"{"agent":"codex","message":"x","key":"a","task":true}"#,
            ),
            &request(
                3,
                "assign",
                r#"{"agent":"codex","message":"x","key":"a","tab":"true"}"#,
            ),
            &request(4, "ask", r#"{"agent":"codex","message":"x"}"#),
            &request(
                5,
                "signal",
                r#"{"action":"open","key":"prompt","item":129}"#,
            ),
            &request(6, "reply", r#"{"id":"wrong","message":"yes","key":"a"}"#),
            &request(7, "inbox", r#"{"parent":1}"#),
            &request(8, "signal", r#"{"action":"open","key":"\u0000"}"#),
            &request(
                9,
                "assign",
                r#"{"agent":"codex","message":"x","key":"a","cwd":"/tmp"}"#,
            ),
        ],
    );
    for row in &rows {
        assert!(row.contains(r#""isError":true"#), "{row}");
    }
    assert_eq!(ms.ok(&["inbox", "--parent", &parent, "--json"]), "[]\n");
    assert_eq!(ms.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn a_subagent_is_bound_to_the_turn_that_launched_it_even_when_the_same_tab_gets_edits() {
    let ms = Moonship::with_agents();
    let parent = open_agent(&ms);
    let args = r#"{"agent":"codex","message":"touch another file","key":"wrong-authority"}"#;
    let start = format!(
        r#"#!/bin/sh
cat >/dev/null
if ! test -f "$HOME/previous";then
    printf '%s' "$MOONSHIP_TURN" >"$HOME/previous"
    file=first
else
    file=second
fi
moonship mcp --review >"$HOME/$file" <<'END'
{INIT}
{TOOLS}
END
if test "$file" = second; then
    MOONSHIP_TURN="$(cat "$HOME/previous")" moonship mcp --review >"$HOME/stale" <<'END'
{INIT}
{TOOLS}
{}
END
fi
echo "checked"
"#,
        request(2, "assign", args)
    );
    std::fs::write(ms.dir.join("bin/codex"), start).unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let first = ms.ok(&["ask", "--parent", &parent, "--json", "codex", "inspect"]);
    let target = first
        .split(r#""terminal":"#)
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap();
    assert_eq!(
        ms.ok(&["assign", "--parent", &parent, &format!("@{target}"), "fix"]),
        "checked\n"
    );
    let read = |name: &str| std::fs::read_to_string(ms.dir.join("home").join(name)).unwrap();
    assert_eq!(read("previous").len(), 32);
    let first = read("first");
    assert!(
        first.contains("moonship_ask")
            && !first.contains("moonship_assign")
            && !first.contains("moonship_signal")
    );
    assert!(read("second").contains("moonship_assign"));
    let stale = read("stale");
    let stale = stale.lines().skip(1).collect::<String>();
    assert!(
        !stale.contains("moonship_assign")
            && !stale.contains("moonship_inbox")
            && !stale.contains("moonship_changes")
            && stale.contains("-32602")
    );
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 1);
}

#[test]
fn review_is_local_explicit_and_bound_to_the_active_terminal_folder() {
    use std::fs;
    use std::io::Write;
    let ms = Moonship::with_agents();
    let project = ms.dir.join("project");
    fs::create_dir_all(&project).unwrap();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("/usr/bin/git")
                .current_dir(&project)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q", "--initial-branch=topic"]);
    fs::write(project.join("line file"), "old\n").unwrap();
    git(&["add", "line file"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-qm",
        "First line",
    ]);
    fs::write(project.join("line file"), "private patch contents\n").unwrap();
    let script = format!(
        r#"
        "$MOONSHIP_EXE" capabilities review --json > "$HOME/guide"
        "$MOONSHIP_EXE" mcp > "$HOME/normal" <<'END'
{INIT}
{TOOLS}
{}
{}
END
        "$MOONSHIP_EXE" mcp --review > "$HOME/opted" <<'END'
{INIT}
{TOOLS}
{}
{}
{}
{}
{}
{}
{}
END
        "$MOONSHIP_EXE" mcp --review --browser --stdio > "$HOME/guide-mcp" <<'END'
{INIT}
{}
END
        "$MOONSHIP_EXE" review changes --json > "$HOME/cli"
        k=$(sed -E 's/.*"change":"([a-f0-9]+)".*/\1/' "$HOME/cli")
        "$MOONSHIP_EXE" review patch "$k" --json > "$HOME/patch"
        "$MOONSHIP_EXE" mcp --stdio --review > "$HOME/patch-tool" <<END
{INIT}
{}
END
        echo READY
        read -r _
    "#,
        request(2, "changes", "{}"),
        request(3, "capabilities", r#"{"topic":"review"}"#),
        request(2, "changes", "{}"),
        request(3, "revisions", "{}"),
        request(4, "worktrees", "{}"),
        request(5, "patch", r#"{"path":"line file"}"#),
        request(6, "changes", r#"{"folder":"/"}"#),
        request(7, "patch", r#"{"change":"../line file"}"#),
        request(8, "changes", r#"{"offset":-1}"#),
        request(9, "capabilities", r#"{"topic":"review"}"#),
        request(2, "patch", r#"{"change":"$k"}"#)
    );
    let out = ms
        .command(&["open", "--", "sh", "-c", &script])
        .current_dir(&project)
        .output()
        .unwrap();
    assert!(out.status.success());
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |s| s.contains(&"READY"));
    let read = |name: &str| fs::read_to_string(ms.dir.join("home").join(name)).unwrap();
    let plain = read("normal");
    assert!(
        !plain.contains("moonship_changes") && !plain.contains("line file"),
        "{plain}"
    );
    assert!(!plain.contains("review changes --json"));
    for guide in [read("guide"), read("guide-mcp")] {
        assert!(guide.contains("review changes --json") && guide.contains("review patch CHANGE"));
        assert!(!guide.contains("line file") && !guide.contains("private patch contents"));
    }
    let opted = read("opted");
    assert!(
        !opted.contains("private patch contents") && !opted.contains(project.to_str().unwrap())
    );
    let rows: Vec<_> = opted.lines().collect();
    assert_eq!(rows.len(), 9, "{opted}");
    for t in ["changes", "revisions", "worktrees", "patch"] {
        assert!(rows[1].contains(&format!("moonship_{t}")), "{t}");
    }
    assert!(
        rows[2].contains("line file") && rows[2].contains("topic"),
        "{}",
        rows[2]
    );
    assert!(rows[3].contains("First line"));
    assert!(rows[4].contains(r#""current":true"#));
    for row in &rows[5..] {
        assert!(row.contains(r#""isError":true"#), "{row}");
    }
    assert!(read("patch").contains("+private patch contents"));
    assert!(read("patch-tool").contains("+private patch contents"));
    assert!(!read("cli").contains("private patch contents"));

    let mut external = ms
        .command(&["mcp", "--review"])
        .current_dir(&project)
        .env("MOONSHIP_TERMINAL", &id)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        external.stdin.take().unwrap(),
        "{INIT}\n{TOOLS}\n{}",
        request(2, "changes", "{}")
    )
    .unwrap();
    let outside = String::from_utf8(external.wait_with_output().unwrap().stdout).unwrap();
    assert!(!outside.contains("moonship_changes") && !outside.contains("line file"));
    assert!(
        !ms.command(&["review", "changes", "--json"])
            .current_dir(&project)
            .env("MOONSHIP_TERMINAL", &id)
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn a_live_review_server_cannot_follow_a_replaced_repository() {
    let ms = Moonship::with_agents();
    let home = ms.dir.join("home");
    std::fs::create_dir_all(home.join("first")).unwrap();
    let script = format!(
        r#"
        set -e
        mkdir ../second
        git init -q
        git -C ../second init -q
        touch original ../second/replacement
        mkfifo "$HOME/input"
        # There before the server is, which a busy computer starts late: the
        # answers of none would be no number, and end the wait for them.
        : > "$HOME/out"
        "$MOONSHIP_EXE" mcp --review < "$HOME/input" > "$HOME/out" &
        child=$!
        exec 3>"$HOME/input"
        cat >&3 <<'END'
{INIT}
{TOOLS}
{}
END
        while [ "$(wc -l < "$HOME/out")" -lt 3 ]; do sleep 0.02; done
        # The project path is unchanged but it denotes a new repository.
        cd ..
        mv first retired
        mv second first
        cd first
        cat >&3 <<'END'
{TOOLS}
{}
END
        exec 3>&-
        wait "$child"
        echo READY
        read -r _
    "#,
        request(2, "changes", "{}"),
        request(3, "changes", "{}")
    );
    let out = ms
        .command(&["open", "--", "sh", "-c", &script])
        .current_dir(home.join("first"))
        .output()
        .unwrap();
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |s| s.contains(&"READY"));
    let output = std::fs::read_to_string(ms.dir.join("home/out")).unwrap();
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 5);
    assert!(lines[1].contains("moonship_changes"), "it has no review tools: {}", lines[1]);
    assert!(lines[2].contains("original"), "it does not name the file: {}", lines[2]);
    assert!(
        !lines[3].contains("moonship_changes") && !lines[4].contains("replacement"),
        "current folder was implicitly trusted"
    );
    assert!(lines[4].contains("-32602") || lines[4].contains(r#""isError":true"#));
}

/// The Core looks where a shell works as it writes after a line. Here it
/// wrote nothing since it went to the project.
#[test]
fn an_agent_that_a_shell_starts_right_after_it_went_to_the_project_has_its_review_tools() {
    let ms = Moonship::with_agents();
    let project = ms.dir.join("home/project");
    std::fs::create_dir_all(&project).unwrap();
    open_client(
        &ms,
        &format!(
            r#"
        cd "$HOME/project"
        git init -q
        touch original
        "$MOONSHIP_EXE" mcp --review > "$HOME/out" <<'END'
{INIT}
{TOOLS}
{}
END"#,
            request(2, "changes", "{}")
        ),
    );
    let output = std::fs::read_to_string(ms.dir.join("home/out")).unwrap();
    let lines: Vec<_> = output.lines().collect();
    assert_eq!(lines.len(), 3, "{output}");
    assert!(lines[1].contains("moonship_changes"), "it has no review tools: {}", lines[1]);
    assert!(lines[2].contains("original"), "it does not name the file: {}", lines[2]);
    // The Terminal is kept in that folder too, not its tools alone.
    let kept = || std::fs::read(ms.dir.join("state/restore")).is_ok_and(|bytes| bytes.windows(13).any(|at| at == b"/home/project"));
    assert!(comes(kept), "its Terminal is kept in another folder");
    // A program that is no shell stays where it was opened.
    let other = ms.open(&[
        "perl",
        "-e",
        r#"chdir "$ENV{HOME}/project" or die; system "\"\$MOONSHIP_EXE\" review changes > ../other 2>&1"; print "READY\n"; <STDIN>"#,
    ]);
    ms.wait_for_screen(&other, |s| s.contains(&"READY"));
    let other = std::fs::read_to_string(ms.dir.join("home/other")).unwrap();
    assert!(other.contains("The project or review changed."), "{other}");
}
