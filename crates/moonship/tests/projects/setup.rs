//! A project's setup: proposed from its main checkout, saved by a person,
//! shown in the list, and never changed by a program in a Terminal.
use super::*;
use std::fs;

#[test]
fn a_project_proposes_its_setup_and_only_a_person_saves_it() {
    let host = Host::new();
    let (repo, _id) = host.saved_repo();
    let root = repo.to_str().unwrap();
    let setup = |args: &[&str]| host.ok(&[&["projects", "setup", root][..], args].concat());
    // Nothing known: no line.
    assert_eq!(setup(&[]), "{}");
    assert!(!host.ok(&["projects", "list"]).contains(r#""setup""#));
    // The one lockfile at the root says how it installs.
    fs::write(repo.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    let proposed = r#"{"command":"pnpm install --frozen-lockfile","on":false,"from":"pnpm-lock.yaml"}"#;
    assert_eq!(setup(&[]), proposed);
    assert!(host.ok(&["projects", "list"]).contains(&format!(r#""setup":{proposed}"#)), "{}", host.ok(&["projects", "list"]));
    // Two of different tools: nothing proposed.
    fs::write(repo.join("package-lock.json"), "{}").unwrap();
    assert_eq!(setup(&[]), "{}");
    fs::remove_file(repo.join("package-lock.json")).unwrap();
    // A tick is the yes; a new dependency asks nothing anew.
    assert_eq!(setup(&["--on"]), proposed.replace("false", "true"));
    fs::write(repo.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\npackages: {}\n").unwrap();
    assert_eq!(setup(&[]), proposed.replace("false", "true"));
    // Another tool's file comes first; what it says is not yet saved.
    fs::write(repo.join("conductor.json"), r#"{"scripts":{"setup":"pnpm i && cp \"$CONDUCTOR_ROOT_PATH/.env\" .env"}}"#).unwrap();
    assert_eq!(setup(&[]), r#"{"command":"pnpm i && cp \"$CONDUCTOR_ROOT_PATH/.env\" .env","on":false,"from":"conductor.json"}"#);
    // One's own words are ticked, and no file changes them.
    assert_eq!(setup(&["--set", "make deps"]), r#"{"command":"make deps","on":true,"from":""}"#);
    fs::write(repo.join("conductor.json"), r#"{"scripts":{"setup":"bun i"}}"#).unwrap();
    assert_eq!(setup(&["--off"]), r#"{"command":"make deps","on":false,"from":""}"#);
    // Cleared, it is what the project proposes, unticked.
    assert_eq!(setup(&["--clear"]), r#"{"command":"bun i","on":false,"from":"conductor.json"}"#);
    // A program in a Terminal cannot change it.
    let out = host.0.join("inside");
    let line = format!(
        "HOME='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' '{bin}' projects setup '{root}' --on > '{out}' 2>&1; echo \"exit $?\" >> '{out}'",
        home = host.0.display(), bin = env!("CARGO_BIN_EXE_moonship"), out = out.display()
    );
    host.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| fs::read_to_string(&out).is_ok_and(|t| t.contains("exit")));
    let said = fs::read_to_string(&out).unwrap();
    assert!(said.contains("cannot change a project's setup") && !said.contains("exit 0"), "{said}");
    assert_eq!(setup(&[]), r#"{"command":"bun i","on":false,"from":"conductor.json"}"#);
}

#[test]
fn over_a_bridge_the_setup_is_the_other_computers() {
    let (here, there) = (Host::new(), Host::new());
    let (repo, _id) = there.saved_repo();
    fs::write(repo.join("uv.lock"), "version = 1\n").unwrap();
    here.bridge_to(&there);
    let root = repo.to_str().unwrap();
    assert_eq!(here.ok(&["--on", "studio", "projects", "setup", root]), r#"{"command":"uv sync --frozen","on":false,"from":"uv.lock"}"#);
    assert_eq!(here.ok(&["--on", "studio", "projects", "setup", root, "--on"]), r#"{"command":"uv sync --frozen","on":true,"from":"uv.lock"}"#);
    assert_eq!(there.ok(&["projects", "setup", root]), r#"{"command":"uv sync --frozen","on":true,"from":"uv.lock"}"#);
    assert!(here.ok(&["--on", "studio", "projects", "list"]).contains(r#""setup":{"command":"uv sync --frozen","on":true"#));
}

/// A stand-in `pnpm` that says where and with what it ran, fails while
/// `$HOME/fail` is there and hangs while `$HOME/hang` is.
const PNPM: &str = r#"#!/bin/sh
echo "pnpm $* in $(pwd -P) root=$MOONSHIP_PROJECT_ROOT path=$MOONSHIP_WORKSPACE_PATH name=$MOONSHIP_WORKSPACE_NAME conductor=$CONDUCTOR_ROOT_PATH" >> "$HOME/setup-ran"
if [ -e "$HOME/hang" ]; then sleep 60; fi
if [ -e "$HOME/fail" ]; then echo "ERR_PNPM_OUTDATED_LOCKFILE"; exit 1; fi
echo "Done in 0.4s"
"#;

/// A stand-in agent that says what it was started with.
const AGENT: &str = r#"#!/bin/sh
echo "agent $* in $(pwd -P) root=${MOONSHIP_PROJECT_ROOT-unset} setup=$(cat "$HOME/setup-ran" 2>/dev/null | wc -l | tr -d ' ')" > "$HOME/agent-started"
exec /bin/cat
"#;

fn ticked(host: &Host) -> (PathBuf, String) {
    let (repo, id) = host.saved_repo();
    fs::write(repo.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    host.install("bin/pnpm", PNPM);
    host.install("bin/codex", AGENT);
    host.ok(&["projects", "setup", repo.to_str().unwrap(), "--on"]);
    (repo, id)
}

fn screen(host: &Host, terminal: &str) -> String {
    host.ok(&["read", terminal])
}

#[test]
fn a_ticked_setup_runs_first_in_the_agents_terminal_and_then_the_agent_as_without_it() {
    let host = Host::new();
    let (repo, id) = ticked(&host);
    let reply = host.ok(&["projects", "create", &id, "Fix the login", "--agent", "codex", "--task", "Fix the login"]);
    let terminal = integer(&reply, "terminal").to_string();
    until(|| host.0.join("agent-started").exists());
    let ran = fs::read_to_string(host.0.join("setup-ran")).unwrap();
    let workspace = PathBuf::from(field(&host.ok(&["projects", "bases", &id]), "destination")).join("fix-the-login");
    let root = repo.canonicalize().unwrap();
    assert_eq!(ran.trim(), format!("pnpm install --frozen-lockfile in {} root={} path={} name=Fix the login conductor={}", workspace.canonicalize().unwrap().display(), root.display(), workspace.display(), root.display()));
    // The agent: after the setup, in the same Terminal, its arguments and
    // environment as without it.
    let started = fs::read_to_string(host.0.join("agent-started")).unwrap();
    assert!(started.contains("Fix the login") && started.contains("root=unset") && started.ends_with("setup=1\n"), "{started}");
    let shown = screen(&host, &terminal);
    assert!(shown.contains("$ pnpm install --frozen-lockfile") && shown.contains("Done in 0.4s"), "{shown}");
    // Nothing runs for the project folder itself, nor where none is ticked.
    host.ok(&["projects", "setup", repo.to_str().unwrap(), "--off"]);
    fs::remove_file(host.0.join("agent-started")).unwrap();
    host.ok(&["projects", "create", &id, "Other", "--agent", "codex", "--task", "Other"]);
    until(|| host.0.join("agent-started").exists());
    assert_eq!(fs::read_to_string(host.0.join("setup-ran")).unwrap().lines().count(), 1);
}

#[test]
fn a_failed_setup_asks_and_runs_again_or_starts_the_agent_anyway_and_control_c_ends_it() {
    let host = Host::new();
    let (_repo, id) = ticked(&host);
    fs::write(host.0.join("fail"), "").unwrap();
    let reply = host.ok(&["projects", "create", &id, "Fails", "--agent", "codex", "--task", "Go"]);
    let terminal = integer(&reply, "terminal").to_string();
    until(|| screen(&host, &terminal).contains("Setup ended with 1."));
    assert!(screen(&host, &terminal).contains("Press Return to start Codex anyway, R to run it again."), "{}", screen(&host, &terminal));
    assert!(screen(&host, &terminal).contains("ERR_PNPM_OUTDATED_LOCKFILE"));
    // R runs it again.
    host.ok(&["write", &terminal, "r"]);
    until(|| fs::read_to_string(host.0.join("setup-ran")).unwrap().lines().count() == 2);
    until(|| screen(&host, &terminal).matches("Setup ended with 1.").count() == 2);
    assert!(!host.0.join("agent-started").exists());
    // Return starts the agent anyway.
    host.ok(&["write", &terminal, "\r"]);
    until(|| host.0.join("agent-started").exists());
    // Control-C ends one that hangs, with the same choice.
    fs::remove_file(host.0.join("fail")).unwrap();
    fs::write(host.0.join("hang"), "").unwrap();
    fs::remove_file(host.0.join("agent-started")).unwrap();
    let reply = host.ok(&["projects", "create", &id, "Hangs", "--agent", "codex", "--task", "Go"]);
    let terminal = integer(&reply, "terminal").to_string();
    until(|| fs::read_to_string(host.0.join("setup-ran")).unwrap().lines().count() == 3);
    std::thread::sleep(std::time::Duration::from_millis(300));
    host.ok(&["write", &terminal, "\u{3}"]);
    until(|| screen(&host, &terminal).contains("Setup was stopped."));
    fs::remove_file(host.0.join("hang")).unwrap();
    host.ok(&["write", &terminal, "R"]);
    until(|| host.0.join("agent-started").exists());
    assert!(screen(&host, &terminal).contains("Done in 0.4s"));
}
