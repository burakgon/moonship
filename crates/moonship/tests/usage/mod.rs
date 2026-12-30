//! `moonship usage`: what each agent's plan has left, asked of stand-ins
//! that answer as the real programs answered in the lab, signed in and
//! out (a file `signed-out` in HOME).
use super::*;

/// Claude Code: answers `initialize` and `get_usage` on its input.
const CLAUDE: &str = include_str!("claude.sh");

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

const CLAUDE_TOLD: &str = r#""claude":{"plan":"Max","windows":[{"kind":"week","scope":"","used":76,"resets":1797627600,"binds":true},{"kind":"week","scope":"Fable","used":86,"resets":1797627600,"binds":false}],"show":0}"#;
const CODEX_TOLD: &str = r#""codex":{"plan":"Pro","windows":[{"kind":"week","scope":"","used":100,"resets":1797887892,"binds":false}],"show":0}"#;
const AGY_TOLD: &str = r#""agy":{"plan":"","windows":[{"kind":"week","scope":"Gemini Models","used":2,"resets":1797737865,"binds":false},{"kind":"five_hours","scope":"Gemini Models","used":0,"resets":null,"binds":false}],"show":0}"#;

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
    unread(&asked_as(ms, args, &[]))
}

/// What was told without the times it was read at.
fn unread(told: &str) -> String {
    let (mut plain, mut rest) = (String::new(), told);
    while let Some(at) = rest.find("\"read\":") {
        let after = &rest[at + 7..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        assert!(digits > 0 && after[digits..].starts_with(','), "{told}");
        plain += &rest[..at];
        rest = &after[digits + 1..];
    }
    plain + rest
}

/// The same with `env` added, and the times it was read at.
fn asked_as(ms: &Moonship, args: &[&str], env: &[(&str, &str)]) -> String {
    let mut command = ms.command(&[&["usage"], args].concat());
    command.envs(env.iter().copied());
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
fn a_profile_is_asked_by_its_own_program_in_its_own_home_and_what_was_read_is_kept_for_minutes() {
    let ms = stand_ins();
    let dir = ms.dir.display().to_string();
    std::fs::create_dir_all(ms.dir.join("other")).unwrap();
    write_program(&ms.dir.join("other/claude-next"), CLAUDE.as_bytes());
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(
        ms.dir.join("config/profiles"),
        format!("[claude]\nmodel = fable\n\n[claude@work]\nname = Work\nprogram = {dir}/other/claude-next\nhome = {dir}/homes/work\nenvironment = NOTE=x\n\n[claude@same]\nmodel = opus\n"),
    )
    .unwrap();
    let homes = || {
        let mut homes: Vec<String> = std::fs::read_to_string(ms.dir.join("home/claude.homes")).unwrap_or_default().lines().map(str::to_owned).collect();
        homes.sort();
        homes
    };
    let told = |show: u32| format!(r#"{{"plan":"Max","windows":[{{"kind":"week","scope":"","used":76,"resets":1797627600,"binds":true}},{{"kind":"week","scope":"Fable","used":86,"resets":1797627600,"binds":false}}],"show":{show}}}"#);
    let work = format!("{dir}/homes/work");

    // Nobody is signed in where nothing is. Its program would make the
    // folder as it starts, which the profile's first start makes for its
    // owner alone: a look runs nothing and makes nothing.
    assert_eq!(asked(&ms, &["--json", "claude@work"]), "{\"claude@work\":{\"problem\":\"signed out\"}}\n");
    assert!(homes().is_empty() && !ms.dir.join("homes").exists());
    // The same where a profile moves the agent by its HOME.
    ms.ok(&["profiles", "add", "claude", "Far"]);
    ms.ok(&["profiles", "set", "claude@far", "environment", &format!("HOME={dir}/far")]);
    assert_eq!(asked(&ms, &["--json", "claude@far"]), "{\"claude@far\":{\"problem\":\"signed out\"}}\n");
    assert!(homes().is_empty() && !ms.dir.join("far").exists());
    ms.ok(&["profiles", "remove", "claude@far"]);
    std::fs::create_dir_all(ms.dir.join("homes/work")).unwrap();

    // Each as it would start: the profile's own program in its own home.
    // Which window to show is the one that holds back the model it starts
    // with: Fable's week for Fable, the week of all for another.
    let first = asked_as(&ms, &["--json", "claude@work", "claude", "claude@same"], &[]);
    assert_eq!(unread(&first), format!("{{\"claude@work\":{},\"claude\":{},\"claude@same\":{}}}\n", told(0), told(1), told(0)));
    // Two profiles that run the same program in the same home are one
    // account: it was asked once for both.
    assert_eq!(homes(), [work.clone(), "none".to_owned()]);

    // What was read will do for minutes: nothing is run, and its time is told.
    let again = asked_as(&ms, &["--json", "--kept", "claude@work", "claude", "claude@same"], &[]);
    assert_eq!(again, first);
    assert_eq!(homes().len(), 2);
    // A person who asks is told anew.
    asked(&ms, &["--json", "claude@work"]);
    assert_eq!(homes(), [work.clone(), work.clone(), "none".to_owned()]);
    // With what the profile adds to its environment.
    let env = std::fs::read_to_string(ms.dir.join("home/claude.env")).unwrap();
    assert!(env.lines().any(|line| line == "NOTE") && env.lines().any(|line| line == "CLAUDE_CONFIG_DIR"), "{env}");

    // Who comes while another asks is told what that one reads.
    std::fs::write(ms.dir.join("home/slow"), "").unwrap();
    let both: Vec<String> = std::thread::scope(|scope| {
        let asked: Vec<_> = (0..2).map(|_| scope.spawn(|| asked(&ms, &["--json", "claude"]))).collect();
        asked.into_iter().map(|asked| asked.join().unwrap()).collect()
    });
    assert_eq!(both, [format!("{{\"claude\":{}}}\n", told(1)), format!("{{\"claude\":{}}}\n", told(1))]);
    assert_eq!(homes().len(), 4, "{:?}", homes());
    std::fs::remove_file(ms.dir.join("home/slow")).unwrap();

    // A Core that runs says what runs each: its file is the one its agents
    // start by, whatever this command's own environment names.
    let terminal = ms.open(&["/bin/sh"]);
    let elsewhere = [("MOONSHIP_SETTINGS", "/nowhere/settings")];
    assert_eq!(unread(&asked_as(&ms, &["--json", "claude@work"], &elsewhere)), format!("{{\"claude@work\":{}}}\n", told(0)));
    assert_eq!(homes().len(), 5);
    assert_eq!(homes().iter().filter(|home| **home == work).count(), 3);
    // One that is not there says so, as one that failed.
    assert_eq!(asked(&ms, &["--json", "claude@gone"]), "{\"claude@gone\":{\"problem\":\"failed\",\"why\":\"There is no profile called claude@gone on this computer.\"}}\n");
    // For a person, each by the name a person gave it.
    let lines = asked(&ms, &["--kept"]);
    assert!(lines.starts_with("Claude Code         Max  week 24% left, resets ") && lines.contains("\nClaude Code · Work  Max  week 24% left, resets "), "{lines}");
    assert_eq!(homes().len(), 5);
    // Another account signs in in the same home: what the first had left
    // is not told of it, and each account's own reading is kept for minutes.
    let signed = |account: &str| std::fs::write(ms.dir.join("home/.claude.json"), format!(r#"{{"oauthAccount":{{"accountUuid":"{account}"}}}}"#)).unwrap();
    for (account, read) in [("one", 6), ("one", 6), ("two", 7), ("two", 7), ("one", 7)] {
        signed(account);
        asked(&ms, &["--json", "--kept", "claude"]);
        assert_eq!(homes().len(), read, "{account}: {:?}", homes());
    }
    // Signed out again, what was read before anybody signed in will do.
    std::fs::remove_file(ms.dir.join("home/.claude.json")).unwrap();
    asked(&ms, &["--json", "--kept", "claude"]);
    assert_eq!(homes().len(), 7);
    assert_eq!(homes().iter().filter(|home| **home == work).count(), 3);
    ms.ok(&["close", &terminal]);
    nothing_left(&ms);
}

#[test]
fn two_profiles_of_one_folder_that_add_the_same_are_one_reading_whatever_program_each_runs_and_one_with_a_key_is_its_own() {
    let ms = stand_ins();
    let dir = ms.dir.display().to_string();
    std::fs::create_dir_all(ms.dir.join("other")).unwrap();
    write_program(&ms.dir.join("other/claude-next"), CLAUDE.as_bytes());
    write_program(&ms.dir.join("other/claude-broken"), b"#!/bin/sh\nexit 3\n");
    std::fs::create_dir_all(ms.dir.join("homes/work")).unwrap();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(
        ms.dir.join("config/profiles"),
        format!(
            "[claude@work]\nname = Work\nhome = {dir}/homes/work\nenvironment = NOTE=x\n\n\
             [claude@nightly]\nprogram = {dir}/other/claude-next\nhome = {dir}/homes/work\nenvironment = NOTE=x\nmodel = opus\narguments = --chrome\n\n\
             [claude@key]\nhome = {dir}/homes/work\nenvironment = NOTE=x ANTHROPIC_API_KEY=k\n\n\
             [claude@broken]\nprogram = {dir}/other/claude-broken\nhome = {dir}/homes/work\nenvironment = NOTE=x\n"
        ),
    )
    .unwrap();
    let asked_in = || std::fs::read_to_string(ms.dir.join("home/claude.homes")).unwrap_or_default().lines().count();
    // Whose folder each uses, and which it is one reading with.
    let told = ms.ok(&["profiles", "--json"]);
    for (id, sign_in, usage) in [("claude@work", "claude@work", "claude@work"), ("claude@nightly", "claude@work", "claude@work"), ("claude@key", "claude@work", "claude@key"), ("claude@broken", "claude@work", "claude@work")] {
        assert!(told.contains(&format!(r#"{{"id":"{id}","#)) && told.contains(&format!(r#""signIn":"{sign_in}","usageOf":"{usage}"}}"#)), "{id}: {told}");
        let at = told.find(&format!(r#"{{"id":"{id}","#)).unwrap();
        assert!(told[at..].split_once('}').unwrap().0.ends_with(&format!(r#""signIn":"{sign_in}","usageOf":"{usage}""#)), "{id}: {told}");
    }
    // Asked at once, as a window asks each: one asks, the other is told
    // what it read; the one with a key of its own is asked apart.
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/slow"), "").unwrap();
    let all = asked(&ms, &["--json", "claude@work", "claude@nightly", "claude@key"]);
    std::fs::remove_file(ms.dir.join("home/slow")).unwrap();
    assert!(all.starts_with(r#"{"claude@work":{"plan":"Max","#) && all.contains(r#"},"claude@nightly":{"plan":"Max","#) && all.contains(r#"},"claude@key":{"plan":"Max","#), "{all}");
    assert_eq!(asked_in(), 2, "{all}");
    // One after the other: what was read will do, for each its own.
    asked(&ms, &["--json", "--kept", "claude@nightly", "claude@key"]);
    assert_eq!(asked_in(), 2);
    // What went wrong with a program of its own is told of its profile alone.
    let broken = asked(&ms, &["--json", "claude@broken"]);
    assert!(broken.contains(r#"{"claude@broken":{"problem":"failed""#), "{broken}");
    let work = asked(&ms, &["--json", "--kept", "claude@work"]);
    assert!(work.contains(r#"{"claude@work":{"plan":"Max""#), "{work}");
    assert_eq!(asked_in(), 3);
    nothing_left(&ms);
}

#[test]
fn a_claude_code_that_gives_no_answer_leaves_what_it_told_last_with_when_and_why() {
    let ms = stand_ins();
    // As one whose limits start anew far from now, and that ends where
    // `gone` is.
    let claude = CLAUDE.replace("2026-12-18T21:00:00+00:00", "2099-01-01T00:00:00+00:00").replace("while IFS=", "[ -e \"$HOME/gone\" ] && exit 0\nwhile IFS=");
    write_program(&ms.dir.join("bin/claude"), claude.as_bytes());
    let homes = || std::fs::read_to_string(ms.dir.join("home/claude.homes")).unwrap_or_default().lines().count();
    let first = asked_as(&ms, &["--json", "claude"], &[]);
    assert!(first.contains(r#""used":76"#) && !first.contains("failed"), "{first}");
    std::fs::write(ms.dir.join("home/gone"), "").unwrap();
    // Asked anew: what stands is the first one, with its own time.
    let last = asked_as(&ms, &["--json", "claude"], &[]);
    let (whole, rest) = last.split_once(r#","failed":"#).unwrap_or_else(|| panic!("{last}"));
    assert_eq!(whole, first.trim_end().strip_suffix("}}").unwrap());
    assert!(rest.trim_start_matches(|c: char| c.is_ascii_digit()) == ",\"why\":\"Claude Code ended without an answer.\"}}\n", "{rest}");
    assert_eq!(homes(), 2);
    // A window that starts anew gets the same, and nothing is run again.
    assert_eq!(asked_as(&ms, &["--json", "--kept", "claude"], &[]), last);
    let words = asked(&ms, &["--kept", "claude"]);
    assert!(words.contains("week 24% left") && words.contains(" (read ") && words.ends_with(": Claude Code ended without an answer.)\n"), "{words}");
    assert_eq!(homes(), 2);
    // It answers again.
    std::fs::remove_file(ms.dir.join("home/gone")).unwrap();
    assert_eq!(asked(&ms, &["--json", "claude"]), unread(&first));
    nothing_left(&ms);
}

#[test]
fn every_agent_named_is_asked_by_its_own_program_and_told_in_one_object() {
    let ms = stand_ins();
    let began = Instant::now();
    let told = asked(&ms, &["--json", "claude", "codex", "agy", "pi", "claude"]);
    assert_eq!(told, format!("{{{CLAUDE_TOLD},{CODEX_TOLD},{AGY_TOLD},\"pi\":{{\"problem\":\"unsupported\"}}}}\n"));
    assert!(began.elapsed() < Duration::from_secs(30), "{:?}", began.elapsed());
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
    // Who is signed in is kept with the reading, in Moonship's own folder,
    // and not printed.
    assert!(!told.contains("example.com"), "{told}");
    let plans: String = std::fs::read_dir(ms.dir.join("run/plans")).unwrap().filter_map(|entry| std::fs::read_to_string(entry.ok()?.path()).ok()).collect();
    assert!(plans.contains(r#""account":"someone@example.com""#), "{plans}");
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
    // Gemini CLI is an agent since 0.29 (a chat by ACP): a name of none is
    // refused instead, with every name there is.
    let wrong = ms.run(&["usage", "nobody"]);
    assert!(!wrong.status.success() && String::from_utf8_lossy(&wrong.stderr).contains("no agent called nobody: claude, codex, agy, opencode, pi, gemini"), "{wrong:?}");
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
    let until = patience();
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
    let until = patience();
    while Command::new("kill").args(["-0", &pid]).stderr(Stdio::null()).status().unwrap().success() {
        assert!(Instant::now() < until, "the stand-in server stayed");
        std::thread::sleep(Duration::from_millis(20));
    }
    nothing_left(&ms);
}
