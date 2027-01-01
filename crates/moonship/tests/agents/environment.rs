use super::*;

const SYSTEM: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const SHELL: &str = if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/bash" };

fn finder(host: &Host, args: &[&str]) -> Output {
    host.command(args).env("PATH", SYSTEM).env("SHELL", SHELL).output().unwrap()
}

fn run(host: &Host, args: &[&str]) -> String {
    let out = finder(host, args);
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    assert!(!String::from_utf8_lossy(&out.stderr).contains("noise"));
    String::from_utf8(out.stdout).unwrap()
}

fn profile(host: &Host) {
    let rc = if cfg!(target_os = "macos") { ".zshrc" } else { ".bash_profile" };
    std::fs::write(host.0.join(rc), r#"echo welcome
echo noise >&2
export PATH="$HOME/tools here:$PATH"
export FIXTURE='one=two
three'
export MOONSHIP_TERMINAL=forged TMUX=foreign OSC7577_TOKEN=foreign
"#).unwrap();
    host.install("tools here/uvx", "#!/bin/sh\nexit 0\n");
}

const CHECK: &str = r#"#!/bin/sh
[ "$1" != exec ] || grep -q question || exit 1
if [ "$FIXTURE" = 'one=two
three' ] && uvx && [ -z "$TMUX" ] && [ "$MOONSHIP_TERMINAL" != forged ] && [ "$OSC7577_TOKEN" != foreign ]; then
    echo ready
else
    echo missing
fi
"#;

#[test]
fn a_workspace_agent_gets_the_interactive_login_exports_and_tools() {
    let host = Host::new();
    profile(&host);
    host.install(".local/bin/codex", CHECK);
    let folder = host.0.join("Notes");
    std::fs::create_dir(&folder).unwrap();
    let list = run(&host, &["projects", "add", folder.to_str().unwrap()]);
    run(&host, &["projects", "share", field(&list, "id"), "Review", "--agent", "codex"]);
    host.ok(&["wait", "1"]);
    assert_eq!(host.ok(&["read", "1"]), "ready");
}

#[test]
fn ask_keeps_shell_exports_separate_from_the_prompt_and_answer() {
    let host = Host::new();
    profile(&host);
    host.install(".local/bin/codex", CHECK);
    let parent = run(&host, &["open", "--", "cat"]);
    let answer = run(&host, &["ask", "--parent", parent.trim(), "codex", "the question"]);
    assert_eq!(answer.trim(), "ready");
}

#[test]
fn a_finder_path_finds_agents_and_ask_providers_outside_the_system_folders() {
    let host = Host::new();
    host.install(".nvm/versions/node/v22.5.1/bin/codex", "#!/bin/sh\nexit 0\n");
    host.install(".local/share/fnm/node-versions/v20.9.0/installation/bin/agy", "#!/bin/sh\nexit 0\n");
    let programs = run(&host, &["agents"]);
    for program in ["codex", "agy"] {
        assert!(programs.contains(&format!("program\t{program}\tavailable\n")), "{programs}");
    }
    assert!(!host.0.join("r/core.pid").exists());
}

#[test]
fn discovery_follows_installs_and_removals_and_never_runs_the_candidates() {
    let host = Host::new();
    std::fs::write(host.0.join(".npmrc"), "prefix = \"${HOME}/npm tools\"\n").unwrap();
    let found = || host.ok(&["agents"]).contains("program\tcodex\tavailable");
    for bin in [
        ".local/share/mise/shims", ".local/share/mise/installs/node/22.9.0/bin",
        ".asdf/shims", ".asdf/installs/nodejs/20.13.1/bin", ".volta/bin",
        "Library/Application Support/fnm/node-versions/v20.1.0/installation/bin",
        ".local/share/pnpm", "Library/pnpm", ".local/share/pnpm/bin",
        ".npm-global/bin", "npm tools/bin", ".yarn/bin", ".bun/bin",
        ".deno/bin", ".nix-profile/bin", ".local/state/nix/profile/bin",
    ] {
        let file = format!("{bin}/codex");
        host.install(&file, "#!/bin/sh\ntouch \"$HOME/ran\"\n");
        assert!(found(), "{bin}");
        std::fs::remove_file(host.0.join(file)).unwrap();
    }
    assert!(!found() && !host.0.join("ran").exists());
}

#[test]
fn a_replaced_shell_leaves_the_callers_exports_and_explicit_program_in_place() {
    let host = Host::new();
    host.install("zsh", "#!/bin/sh\nexport SOURCE=partial\necho noise\nexec /usr/bin/true\n");
    host.install(".volta/bin/codex", "#!/bin/sh\necho wrong\n");
    host.install("bin/codex", "#!/bin/sh\n[ \"$SOURCE\" = caller ] && echo ready\n");
    let out = host.command(&["open", "--", "codex"]).env("SHELL", host.0.join("zsh")).env("SOURCE", "caller").output().unwrap();
    assert!(out.status.success());
    host.ok(&["wait", "1"]);
    assert_eq!(host.ok(&["read", "1"]), "ready");
}

#[test]
fn an_agent_started_from_a_shell_keeps_what_that_shell_exports() {
    let host = Host::new();
    let rc = if cfg!(target_os = "macos") { ".zshrc" } else { ".bash_profile" };
    // Codex by its word, from the user's real login shell: its stand-in
    // first on the PATH that shell ends with, before the folders the
    // system's startup files put first (on a Mac Homebrew's, where a real
    // one may be).
    std::fs::write(host.0.join(rc), "export ACCOUNT=usual\nexport PATH=\"$HOME/bin:$PATH\"\n").unwrap();
    host.install("bin/codex", "#!/bin/sh\necho \"$ACCOUNT\"\n");
    let out = host.command(&["open", "--", "codex"]).env("SHELL", SHELL).env("ACCOUNT", "chosen").output().unwrap();
    assert!(out.status.success());
    host.ok(&["wait", "1"]);
    assert_eq!(host.ok(&["read", "1"]), "chosen");
}

#[test]
fn an_empty_home_and_relative_search_paths_never_choose_the_project() {
    let host = Host::new();
    host.install("codex", "#!/bin/sh\nexit 1\n");
    host.install(".local/bin/codex", "#!/bin/sh\nexit 1\n");
    let out = host.command(&["agents"]).env("HOME", "").env("PATH", ":.:.local/bin:/usr/bin:/bin").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8(out.stdout).unwrap().contains("program\tcodex\tmissing"));
}

#[test]
fn a_startup_file_can_redirect_its_output_without_capturing_exports() {
    let host = Host::new();
    host.install("bash", r#"#!/bin/sh
exec > "$HOME/banner" 2>&1
echo hello
export FIXTURE=private
exec /bin/bash --norc --noprofile "$@"
"#);
    host.install(".volta/bin/codex", "#!/bin/sh\n[ \"$FIXTURE\" = private ] && echo ready\n");
    let out = host.command(&["open", "--", "codex"]).env("SHELL", host.0.join("bash")).output().unwrap();
    assert!(out.status.success());
    host.ok(&["wait", "1"]);
    let banner = std::fs::read(host.0.join("banner")).unwrap();
    assert!(banner.starts_with(b"hello") && !banner.windows(7).any(|s| s == b"private"));
    assert_eq!(host.ok(&["read", "1"]), "ready");
}

#[test]
fn closing_or_interrupting_a_terminal_during_login_ends_its_detached_shell() {
    for action in [&["close", "1"][..], &["write", "1", "\x03"]] {
        let host = Host::new();
        host.install("bash", "#!/bin/sh\necho $$ > \"$HOME/shell-pid\"\nexec sleep 15\n");
        host.install(".volta/bin/codex", "#!/bin/sh\ntouch \"$HOME/ran\"\n");
        let out = host.command(&["open", "--", "codex"]).env("SHELL", host.0.join("bash")).output().unwrap();
        assert!(out.status.success());
        let file = host.0.join("shell-pid");
        until(|| std::fs::metadata(&file).is_ok_and(|m| m.len() > 0));
        let pid = std::fs::read_to_string(file).unwrap();
        host.ok(action);
        until(|| !Command::new("kill").args(["-0", pid.trim()]).output().unwrap().status.success());
        assert!(!host.0.join("ran").exists());
    }
}

#[test]
fn a_slow_login_cannot_read_the_terminal_or_stop_the_core_and_no_agent_starts_without_it() {
    let host = Host::new();
    host.install("bash", r#"#!/bin/sh
echo banner
echo private >&2
[ ! -t 0 ] && ! read -r response || exit 1
echo $$ > "$HOME/probing"
sleep 600
"#);
    host.install(".local/bin/codex", "#!/bin/sh\ntouch \"$HOME/ran\"\n");
    let command = |args: &[&str]| {
        host.command(args).env("SHELL", host.0.join("bash")).env("PATH", SYSTEM).output().unwrap()
    };
    let before = command(&["agents"]);
    assert!(before.status.success() && !host.0.join("probing").exists());
    // As `codex` is started, and it waits three seconds in place of thirty.
    let out = command(&["open", "--", "/usr/bin/env", "MOONSHIP_TEST_SHELL_MS=3000", env!("CARGO_BIN_EXE_moonship"), "exec-agent", "codex"]);
    assert!(out.status.success());
    until(|| host.0.join("probing").exists());
    assert_eq!(host.ok(&["layout"]), "tab 1");
    until(|| host.ok(&["read", "1"]).contains("Press Return to try again"));
    let (said, log) = (host.ok(&["read", "1"]), std::fs::read_to_string(host.0.join("r/core.log")).unwrap());
    assert!(said.starts_with("Your login shell did not answer within 3 seconds.") && !host.0.join("ran").exists(), "{said}");
    for told in ["banner", "private"] {
        assert!(!said.contains(told) && !log.contains(told), "{said}\n{log}");
    }
    let pid = std::fs::read_to_string(host.0.join("probing")).unwrap();
    assert!(!Command::new("kill").args(["-0", pid.trim()]).output().unwrap().status.success());
}

/// As where a startup file leaves it: then it is the same each time, and what
/// Moonship finds by itself is all there is.
#[test]
fn an_agent_starts_where_the_login_ends_without_a_word_and_finds_its_node() {
    let host = Host::new();
    host.install("bash", "#!/bin/sh\nexit 1\n");
    let bin = ".nvm/versions/node/v20.11.0/bin";
    // Not called node: the system may have one of that name.
    host.install(&format!("{bin}/node-of-nvm"), "#!/bin/sh\necho node\n");
    host.install(&format!("{bin}/codex"), "#!/usr/bin/env node-of-nvm\n");
    let out = host.command(&["open", "--", "codex"]).env("SHELL", host.0.join("bash")).env("PATH", SYSTEM).output().unwrap();
    assert!(out.status.success());
    until(|| !host.ok(&["read", "1"]).is_empty());
    assert_eq!(host.ok(&["read", "1"]), "node");
}

#[test]
fn a_custom_provider_keeps_one_capture_across_turns() {
    let host = Host::new();
    host.install("fish", r#"#!/bin/sh
echo ran >> "$HOME/count"
export SOURCE=profile
exec /bin/bash --norc --noprofile "$@"
"#);
    host.install(".config/moonship/agents/reviewer", r#"#!/bin/sh
cat >/dev/null
[ -n "$MOONSHIP_TURN" ] && [ "$MOONSHIP_MODE" = ask ] && [ "$SOURCE" = profile ] && echo checked
"#);
    host.ok(&["open", "--", "cat"]);
    for agent in ["reviewer", "@2"] {
        let out = host.command(&["ask", "--parent", "1", agent, "Check"]).env("SHELL", host.0.join("fish")).output().unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, b"checked\n");
    }
    assert_eq!(std::fs::read_to_string(host.0.join("count")).unwrap(), "ran\n");
}

#[test]
fn a_bridge_uses_only_the_remote_installation_and_profile() {
    let (here, there) = (Host::new(), Host::new());
    there.install(".volta/bin/codex", CHECK);
    profile(&there);
    here.install("bin/codex", "#!/bin/sh\nexit 42\n");
    // SSH starts the server with the target machine's login shell and a
    // system path. Nothing from the client's shell should reach it.
    here.bridge_with_shell(&there, SHELL, SYSTEM);
    let programs = here.ok(&["--on", "studio", "agents"]);
    assert!(programs.contains("program\tcodex\tavailable"));
    here.ok(&["--on", "studio", "open", "--", "cat"]);
    let answer = here.ok(&["--on", "studio", "ask", "--parent", "1", "codex", "question"]);
    assert_eq!(answer, "ready");
    assert!(here.ok(&["layout"]).is_empty());
}

#[test]
fn a_workspace_keeps_the_checked_program_even_when_the_profile_shadows_it() {
    let host = Host::new();
    profile(&host);
    host.install("tools here/codex", "#!/bin/sh\necho wrong\n");
    for (v, result) in [("v22.9.0", "old"), ("v22.10.0", "new"), ("v23.0.0", "other")] {
        host.install(&format!(".nvm/versions/node/{v}/bin/codex"), &format!("#!/bin/sh\necho {result}\n"));
    }
    std::fs::create_dir(host.0.join(".nvm/alias")).unwrap();
    std::fs::write(host.0.join(".nvm/alias/default"), "22\n").unwrap();
    let folder = host.0.join("Notes");
    std::fs::create_dir(&folder).unwrap();
    let list = run(&host, &["projects", "add", folder.to_str().unwrap()]);
    let id = field(&list, "id");
    let wrong = host.0.join("tools here/codex");
    assert_eq!(host.core(&["share", id, "Wrong", "codex", wrong.to_str().unwrap()])[0], 4);
    run(&host, &["projects", "share", id, "Right", "--agent", "codex"]);
    host.ok(&["wait", "1"]);
    assert_eq!(host.ok(&["read", "1"]), "new");
}

/// A person's startup files are their own word on `PORT`. Codex is told in
/// words: a server that it starts goes on for every workspace.
#[test]
fn an_agent_has_the_ports_of_its_workspace_unless_the_startup_files_say_another_and_codex_has_none() {
    let host = Host::new();
    let told = host.0.join("told");
    for name in ["claude", "codex"] {
        host.install(&format!(".local/bin/{name}"), &format!("#!/bin/sh\nprintf '%s %s %s' \"${{PORT--}}\" \"${{MOONSHIP_PORT--}}\" \"${{CONDUCTOR_PORT--}}\" > '{0}.p'; mv '{0}.p' '{0}'\n", told.display()));
    }
    let main = field(&run(&host, &["projects", "add", host.repo().to_str().unwrap()]), "id").to_owned();
    let made = |name: &str, agent: &str| {
        run(&host, &["projects", "create", &main, name, "--agent", agent]);
        let said = written(&told);
        std::fs::remove_file(&told).unwrap();
        let list = host.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap().to_owned();
        (said, integer(&row, "port"))
    };
    let (said, first) = made("One", "claude");
    assert_eq!(said, format!("{first} {first} {first}"));
    assert_eq!(made("Two", "codex").0, "- - -");
    let rc = if cfg!(target_os = "macos") { ".zshrc" } else { ".bash_profile" };
    std::fs::write(host.0.join(rc), "export PORT=4000\n").unwrap();
    let (said, first) = made("Three", "claude");
    assert_eq!(said, format!("4000 {first} {first}"));
    // Which Codex has as well: only what Moonship told is left out.
    assert_eq!(made("Four", "codex").0, "4000 - -");
}
