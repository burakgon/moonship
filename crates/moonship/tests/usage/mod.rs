//! `moonship usage`: what each agent's plan has left, asked of stand-ins
//! that answer as the real programs answered in the lab, signed in and
//! out (a file `signed-out` in HOME).
use super::*;

/// Claude Code: answers `initialize` and `get_usage` on its input.
const CLAUDE: &str = r#"#!/bin/sh
echo "$*" > "$HOME/claude.args"
pwd -P > "$HOME/claude.cwd"
env | cut -d= -f1 | sort > "$HOME/claude.env"
while IFS= read -r line; do
  case $line in
    *'"initialize"'*)
      if [ -e "$HOME/signed-out" ]; then echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"tokenSource":"none","apiProvider":"firstParty"}}}}'
      else echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"someone@example.com","organization":"Example","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}}}}'; fi ;;
    *'"get_usage"'*)
      if [ -e "$HOME/signed-out" ]; then echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":null,"rate_limits_available":false,"rate_limits":null}}}'
      else echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":76,"resets_at":"2026-12-18T21:00:00+00:00","scope":null,"is_active":true},{"kind":"weekly_scoped","group":"weekly","percent":86,"resets_at":"2026-12-18T21:00:00+00:00","scope":{"model":{"display_name":"Fable"}},"is_active":false}]}}}}'; fi ;;
  esac
done
"#;

/// Codex's `app-server` on stdio.
const CODEX: &str = r#"#!/bin/sh
echo "argv $*" >> "$HOME/codex.log"
[ "$*" = app-server ] || exit 3
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{"id":1,"result":{"userAgent":"stand-in"}}' ;;
    *'"account/rateLimits/read"'*)
      if [ -e "$HOME/signed-out" ]; then echo '{"error":{"code":-32600,"message":"codex account authentication required to read rate limits"},"id":2}'
      else echo '{"id":2,"result":{"rateLimits":{"limitId":"codex","planType":"pro","primary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":1797887892},"secondary":null}}}'; fi ;;
    *'"getAuthStatus"'*) echo '{"id":3,"result":{"authMethod":null,"authToken":null,"requiresOpenaiAuth":true}}' ;;
  esac
done
"#;

/// Antigravity's `usage --json`.
const AGY: &str = r#"#!/bin/sh
echo "$* $AGY_CLI_DISABLE_AUTO_UPDATE" > "$HOME/agy.args"
if [ -e "$HOME/signed-out" ]; then echo 'Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.' >&2; exit 1; fi
echo '{"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.98,"reset_time":"2026-12-20T03:37:45Z"},{"id":"gemini-5h","window":"5h","remaining_fraction":1}]}]}}}'
"#;

const CLAUDE_TOLD: &str = r#""claude":{"plan":"Max","windows":[{"kind":"week","scope":"","used":76,"resets":1797627600,"binds":true},{"kind":"week","scope":"Fable","used":86,"resets":1797627600,"binds":false}]}"#;
const CODEX_TOLD: &str = r#""codex":{"plan":"Pro","windows":[{"kind":"week","scope":"","used":100,"resets":1797887892,"binds":false}]}"#;
const AGY_TOLD: &str = r#""agy":{"plan":"","windows":[{"kind":"week","scope":"Gemini Models","used":2,"resets":1797737865,"binds":false},{"kind":"five_hours","scope":"Gemini Models","used":0,"resets":null,"binds":false}]}"#;

/// A Moonship whose claude, codex and agy are the stand-ins.
fn stand_ins() -> Moonship {
    let ms = Moonship::with_agents();
    for (name, script) in [("claude", CLAUDE), ("codex", CODEX), ("agy", AGY)] {
        write_program(&ms.dir.join("bin").join(name), script.as_bytes());
    }
    ms
}

/// `moonship usage …` as a Claude Code session runs it, in a Terminal of
/// Moonship's, within two minutes.
fn asked(ms: &Moonship, args: &[&str]) -> String {
    let mut command = ms.command(&[&["usage"], args].concat());
    command.env("CLAUDECODE", "1").env("CLAUDE_CODE_SESSION_ID", "the-asking-session").env("CLAUDE_CODE_MESSAGING_SOCKET", "/nowhere")
        .env("MOONSHIP_TERMINAL", "7").env("OSC7577_TOKEN", "secret").env("CODEX_THREAD_ID", "a-thread");
    let child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let pid = child.id().to_string();
    let (send, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(child.wait_with_output()));
    let out = done.recv_timeout(Duration::from_secs(120)).unwrap_or_else(|_| {
        let _ = Command::new("kill").args(["-9", &pid]).status();
        panic!("`moonship usage` did not end within two minutes");
    }).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// Nothing of the stand-ins runs, and no folder of an asking is left.
fn nothing_left(ms: &Moonship) {
    let found = Command::new("pgrep").args(["-f", &format!("{}/bin/", ms.dir.display())]).output().unwrap();
    assert!(found.stdout.is_empty(), "still running: {}", String::from_utf8_lossy(&found.stdout));
    let left: Vec<_> = std::fs::read_dir(ms.dir.join("run")).map(|dir| dir.flatten().map(|entry| entry.file_name()).collect()).unwrap_or_default();
    assert!(left.iter().all(|name| !name.to_string_lossy().starts_with("usage-")), "{left:?}");
}

#[test]
fn every_agent_named_is_asked_by_its_own_program_and_told_in_one_object() {
    let ms = stand_ins();
    let began = Instant::now();
    let told = asked(&ms, &["--json", "claude", "codex", "agy", "pi", "claude"]);
    assert_eq!(told, format!("{{{CLAUDE_TOLD},{CODEX_TOLD},{AGY_TOLD},\"pi\":{{\"problem\":\"unsupported\"}}}}\n"));
    assert!(began.elapsed() < Duration::from_secs(10), "{:?}", began.elapsed());
    let home = ms.dir.join("home");
    let read = |name: &str| std::fs::read_to_string(home.join(name)).unwrap();
    assert_eq!(read("claude.args"), "-p --input-format stream-json --output-format stream-json --verbose --no-session-persistence --setting-sources  --strict-mcp-config\n");
    // In an empty folder of its own, never the one Moonship was asked in.
    let folder = read("claude.cwd");
    assert!(folder.starts_with(&format!("{}/usage-", ms.dir.join("run").display())), "{folder}");
    // Neither as part of the session that asked nor for a Terminal.
    let env = read("claude.env");
    for name in ["CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_MESSAGING_SOCKET", "MOONSHIP_TERMINAL", "OSC7577_TOKEN", "CODEX_THREAD_ID"] {
        assert!(!env.lines().any(|line| line == name), "{name} was passed on");
    }
    assert_eq!(read("codex.log"), "argv app-server\n");
    assert_eq!(read("agy.args"), "usage --json true\n");
    nothing_left(&ms);
}

#[test]
fn a_line_for_each_tells_the_window_that_holds_it_back_first() {
    let ms = stand_ins();
    let told = asked(&ms, &["claude", "codex", "agy"]);
    let lines: Vec<&str> = told.lines().collect();
    assert_eq!(lines.len(), 3, "{told}");
    assert!(lines[0].starts_with("Claude Code  Max  week 24% left, resets ") && lines[0].ends_with("  ·  Fable week 14% left"), "{told}");
    assert!(lines[1].starts_with("Codex        Pro  week used up, resets "), "{told}");
    assert!(lines[2].starts_with("Antigravity  Gemini Models week 98% left, resets ") && lines[2].ends_with("  ·  Gemini Models 5 hours 100% left"), "{told}");
    // Signed out, each as its program says it.
    std::fs::write(ms.dir.join("home/signed-out"), "").unwrap();
    assert_eq!(asked(&ms, &["claude", "codex", "agy"]), "Claude Code  signed out\nCodex        signed out\nAntigravity  signed out\n");
    assert_eq!(asked(&ms, &["--json", "agy", "codex"]), "{\"agy\":{\"problem\":\"signed out\"},\"codex\":{\"problem\":\"signed out\"}}\n");
    nothing_left(&ms);
}

#[test]
fn without_names_every_agent_installed_is_asked_and_one_not_installed_says_so() {
    let ms = stand_ins();
    // The stand-ins of OpenCode and Pi are never run: they tell no limits.
    let told = asked(&ms, &["--json"]);
    assert_eq!(told, format!("{{{CLAUDE_TOLD},{CODEX_TOLD},\"opencode\":{{\"problem\":\"unsupported\"}},\"pi\":{{\"problem\":\"unsupported\"}},{AGY_TOLD}}}\n"));
    std::fs::remove_file(ms.dir.join("bin/agy")).unwrap();
    assert_eq!(asked(&ms, &["antigravity"]), "Antigravity  not installed\n");
    assert!(!asked(&ms, &[]).contains("Antigravity"));
    let wrong = ms.run(&["usage", "gemini"]);
    assert!(!wrong.status.success() && String::from_utf8_lossy(&wrong.stderr).contains("no agent called gemini"), "{wrong:?}");
    nothing_left(&ms);
}

#[test]
fn where_codexs_shared_server_runs_it_is_asked_there_and_nothing_is_started() {
    let ms = stand_ins();
    write_program(&ms.dir.join("bin/codex"), include_str!("../chat/shared.pl").as_bytes());
    let home = ms.dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let started = Command::new(ms.dir.join("bin/codex")).args(["app-server", "daemon", "start"]).env("HOME", &home).env_remove("CODEX_HOME").output().unwrap();
    assert!(String::from_utf8_lossy(&started.stdout).contains("\"started\""), "{started:?}");
    // Its pid comes a moment after its socket.
    let until = Instant::now() + Duration::from_secs(5);
    let pid = loop {
        match std::fs::read_to_string(home.join(".codex/stand-in-server.pid")) {
            Ok(pid) if !pid.is_empty() => break pid,
            _ => assert!(Instant::now() < until, "the stand-in server told no pid"),
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(asked(&ms, &["--json", "codex"]), format!("{{{CODEX_TOLD}}}\n"));
    std::fs::write(home.join("codex-signed-out"), "").unwrap();
    assert_eq!(asked(&ms, &["--json", "codex"]), "{\"codex\":{\"problem\":\"signed out\"}}\n");
    // Asked twice at the server, and no Codex was started for it.
    let log = std::fs::read_to_string(home.join("codex.log")).unwrap();
    assert_eq!(log.lines().filter(|line| line.starts_with("argv")).collect::<Vec<_>>(), ["argv app-server daemon start"], "{log}");
    assert_eq!(log.lines().filter(|line| *line == "account/rateLimits/read ").count(), 2, "{log}");
    // The server leaves, as it does once its folder is gone; it was the
    // test's.
    let command = Command::new("ps").args(["-o", "command=", "-p", &pid]).output().unwrap();
    assert!(String::from_utf8_lossy(&command.stdout).contains(&*ms.dir.to_string_lossy()));
    std::fs::remove_dir_all(home.join(".codex")).unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while Command::new("kill").args(["-0", &pid]).stderr(Stdio::null()).status().unwrap().success() {
        assert!(Instant::now() < until, "the stand-in server stayed");
        std::thread::sleep(Duration::from_millis(20));
    }
    nothing_left(&ms);
}
