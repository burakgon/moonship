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
    let owner = ms.open(&["sleep", "60"]);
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
fn the_same_call_starts_one_visible_tab_and_only_its_opener_can_collect_the_result() {
    let ms = Moonship::with_agents();
    std::fs::write(
        ms.dir.join("bin/codex"),
        "#!/bin/sh\ncat >/dev/null\necho run >>\"$HOME/count\"\necho 'verified result'\n",
    )
    .unwrap();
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
    assert!(!layout.contains("helper "), "{layout}");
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
moonship mcp >"$HOME/$file" <<'END'
{INIT}
{TOOLS}
END
if test "$file" = second; then
    MOONSHIP_TURN="$(cat "$HOME/previous")" moonship mcp >"$HOME/stale" <<'END'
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
            && stale.contains("-32602")
    );
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 1);
}
