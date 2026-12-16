use super::*;
use std::fs;
use std::io::Write;
use std::process::Stdio;

const RECORD: &str = r#"#!/bin/sh
set -eu
printf '%s\0' "$@" >> "$HOME/$MOONSHIP_TERMINAL.args"
pwd > "$HOME/$MOONSHIP_TERMINAL.ready"
exec /bin/cat
"#;

fn recorded(host: &Host, terminal: u64) -> String {
    until(|| host.0.join(format!("{terminal}.ready")).is_file());
    fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap()
}

#[test]
fn each_interactive_agent_gets_one_literal_first_message_on_its_computer() {
    let (here, there) = (Host::new(), Host::new());
    let repo = there.repo();
    let source = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    let agents = ["claude", "codex", "opencode", "pi", "agy"];
    for name in agents {
        there.install(&format!("bin/{name}"), RECORD);
    }
    there.install(".config/moonship/agents/custom", RECORD);
    here.bridge_to(&there);
    let list = here.ok(&["--on", "studio", "projects", "list"]);
    assert!(list.contains(r#""workspaceTasks":true"#), "{list}");
    assert!(list.contains(r#""taskAgents":["claude","codex","opencode","pi","agy"]"#), "{list}");
    let choices = here.ok(&["--on", "studio", "projects", "bases", id]);
    assert!(choices.contains(r#""agents":["claude","codex","opencode","pi","agy"]"#), "{choices}");
    for (i, agent) in agents.iter().enumerate() {
        let command = if i % 2 == 0 { "create" } else { "share" };
        let task = "--help 'quote' \"$HOME\" $(touch escaped)\n/second 🪐\n";
        let reply = here.ok(&["--on", "studio", "projects", command, id, agent, "--task", task, "--agent", agent]);
        let n = integer(&reply, "terminal");
        let expected = match *agent {
            "opencode" => format!("--prompt={task}\0"),
            "agy" => format!("--prompt-interactive={task}\0"),
            _ => format!("--\0{task}\0"),
        };
        assert_eq!(recorded(&there, n), expected, "{agent}");
        assert_eq!(field(&reply, "name"), *agent);
    }
    let pi = here.ok(&["--on", "studio", "projects", "share", id, "Read", "--agent", "pi", "--task", "@notes"]);
    assert_eq!(recorded(&there, integer(&pi, "terminal")), "--\0 @notes\0");
    // Only the local CLI interprets a dash as stdin. On the wire it is the message.
    let mut child = here.command(&["--on", "studio", "projects", "share", id, "Dash", "--agent", "codex", "--task", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"-").unwrap();
    let answer = child.wait_with_output().unwrap();
    assert!(answer.status.success());
    assert_eq!(recorded(&there, integer(&String::from_utf8(answer.stdout).unwrap(), "terminal")), "--\0-\0");
    assert_eq!(here.ok(&["layout"]), "");
    assert!(!there.ok(&["projects", "list"]).contains("escaped"));
    assert!(!repo.join("escaped").exists());
}

#[test]
fn stdin_and_a_lost_reply_never_send_the_task_again_after_handoff_or_restore() {
    let host = Host::new();
    host.install("bin/codex", RECORD);
    let source = host.ok(&["projects", "add", "~"]);
    let id = field(&source, "id");
    let task = format!("/review\n{}\n", "x".repeat(16375));
    assert_eq!(task.len(), 16384);
    let mut command = host.command(&["projects", "share", id, "Inspect", "--agent", "codex", "--task", "-"]);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(task.as_bytes()).unwrap();
    assert!(child.wait_with_output().unwrap().status.success());
    assert_eq!(recorded(&host, 1), format!("--\0{task}\0"));
    // The worker goes away immediately after submitting the launch.
    let exe = host.0.join("bin/codex");
    drop(host.worker(&["share", id, "Another", "codex", exe.to_str().unwrap(), "second task"]));
    assert_eq!(recorded(&host, 2), "--\0second task\0");
    host.ok(&["handoff"]);
    assert!(host.ok(&["projects", "list"]).contains("Another"));
    host.ok(&["shutdown"]);
    for entry in fs::read_dir(host.0.join("state")).unwrap().flatten() {
        let bytes = fs::read(entry.path()).unwrap();
        assert!(!bytes.windows(7).any(|w| w == b"/review" || w == b"second "));
    }
    host.ok(&["restore"]);
    for n in ["1", "2"] {
        host.ok(&["write", n, "echo re''stored\r"]);
        until(|| host.ok(&["read", n]).contains("restored"));
    }
    assert_eq!(recorded(&host, 1), format!("--\0{task}\0"));
    assert_eq!(recorded(&host, 2), "--\0second task\0");
    assert!(!host.0.join("3.args").exists());
}

#[test]
fn an_invalid_first_message_or_program_never_leaves_a_workspace() {
    let host = Host::new();
    host.install("bin/codex", RECORD);
    host.install(".config/moonship/agents/custom", RECORD);
    let repo = host.repo();
    let source = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    for command in ["create", "share"] {
        for args in [
            &["--task", "test"][..],
            &["--task", "test", "--agent", "custom"],
            &["--task", "test", "--agent", "pi"],
            &["--task", "  \n", "--agent", "codex"],
            &["--task", &"x".repeat(16385), "--agent", "codex"],
            &["--task", "test", "--agent", "codex", "--task", "again"],
        ] {
            host.fails(&[&["projects", command, id, "Review"][..], args].concat());
        }
    }
    // A new CLI can find a different installation than a running Core.
    // They must agree before even the destination parent is made.
    host.install("other/codex", RECORD);
    for command in ["create", "share"] {
        let out = host.command(&["projects", command, id, "Review", "--agent", "codex", "--task", "test"])
            .env("PATH", format!("{}/other:/usr/bin:/bin", host.0.display())).output().unwrap();
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("agent"));
    }
    assert_eq!(host.core(&["share", id, "Review", "codex", "/bin/sh", "test"])[0], 4);
    assert_eq!(host.core(&["share", id, "Review", "codex", host.0.join("bin/codex").to_str().unwrap(), "a\0b"])[0], 4);
    assert_eq!(host.ok(&["projects", "list"]), source);
    assert_eq!(host.ok(&["layout"]), "");
    assert!(!host.0.join("Moonship Workspaces").exists());
}
