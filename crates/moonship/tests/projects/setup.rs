//! A project's setup: proposed from its main checkout, saved by a person,
//! shown in the list, and never changed by a program in a Terminal.
use super::together::Two;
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
    // A tick with the command it was shown for ticks only that one: one the
    // file changed since stays unticked, with what the file says now.
    fs::write(repo.join("conductor.json"), r#"{"scripts":{"setup":"bun install"}}"#).unwrap();
    assert_eq!(setup(&["--on", "bun i"]), r#"{"command":"bun install","on":false,"from":"conductor.json"}"#);
    assert_eq!(setup(&["--on", "bun install"]), r#"{"command":"bun install","on":true,"from":"conductor.json"}"#);
    fs::write(repo.join("conductor.json"), r#"{"scripts":{"setup":"bun i"}}"#).unwrap();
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
    assert!(said.contains("nothing there can change a project's setup") && !said.contains("exit 0"), "{said}");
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
/// `$HOME/fail` is there and hangs while `$HOME/hang` is, in a `sleep` of
/// its own for the seconds it says.
const PNPM: &str = r#"#!/bin/sh
echo "pnpm $* in $(pwd -P) root=$MOONSHIP_PROJECT_ROOT path=$MOONSHIP_WORKSPACE_PATH name=$MOONSHIP_WORKSPACE_NAME conductor=$CONDUCTOR_ROOT_PATH" >> "$HOME/setup-ran"
echo "Progress: resolved 1, reused 1"
if [ -e "$HOME/hang" ]; then t=$(cat "$HOME/hang"); sleep "${t:-60}"; fi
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

/// A Moonship whose person's shell is `shell`, whose startup file says
/// things on both outputs, puts a stand-in pnpm on the PATH and defines a
/// function, as pnpm's and bun's installers, nvm, fnm and mise do in
/// .zshrc, which only an interactive shell reads; bash, as a login shell,
/// reads .bash_profile. The project's setup is `pnpm install … && nvmish
/// use`, ticked.
fn their_shell(shell: &str) -> (Host, PathBuf, String) {
    let host = Host::new();
    // The Core, and so its Terminals, have the shell of what started it.
    let out = host.command(&["projects", "list"]).env("SHELL", shell).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let file = if shell.ends_with("/zsh") { ".zshrc" } else { ".bash_profile" };
    fs::write(
        host.0.join(file),
        format!("echo '{file} says hello'\necho '{file} warns' >&2\nexport PATH=\"$HOME/from-rc:$PATH\"\nnvmish() {{ echo \"nvm-like function in $(pwd -P): $*\"; }}\n"),
    )
    .unwrap();
    host.install("from-rc/pnpm", PNPM);
    host.install("bin/codex", AGENT);
    let (repo, id) = host.saved_repo();
    fs::write(repo.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    host.ok(&["projects", "setup", repo.to_str().unwrap(), "--set", "pnpm install --frozen-lockfile && nvmish use"]);
    (host, repo, id)
}

/// Whether a process runs with exactly these words, on this computer.
fn running(words: &str) -> bool {
    let out = Command::new("ps").args(["-A", "-o", "command="]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().any(|line| line.trim() == words)
}

/// What a person's own Terminal finds, the setup finds; what the startup
/// files print is not shown; Control-C ends the shell and all it runs, and
/// then the question is asked: for a setup whose program has a child of
/// its own (`hangs`, the seconds of its `sleep`) and for one that is the
/// command itself and ignores nothing (`sleep SLEEPS`).
fn in_a_terminal_with(shell: &str, hangs: &str, sleeps: &str) {
    let (host, repo, id) = their_shell(shell);
    let reply = host.ok(&["projects", "create", &id, "Their shell", "--agent", "codex", "--task", "Go"]);
    let terminal = integer(&reply, "terminal").to_string();
    until(|| host.0.join("agent-started").exists());
    let shown = screen(&host, &terminal);
    let workspace = PathBuf::from(field(&host.ok(&["projects", "bases", &id]), "destination")).join("their-shell").canonicalize().unwrap();
    assert!(shown.contains("$ pnpm install --frozen-lockfile && nvmish use") && shown.contains("Done in 0.4s"), "{shown}");
    // Its line as long as the folder's name, over two of the screen.
    assert!(shown.replace('\n', "").contains(&format!("nvm-like function in {}: use", workspace.display())), "{shown}");
    for unseen in ["says hello", "warns", "job control", "logout", "not found", "ttou"] {
        assert!(!shown.contains(unseen), "{unseen}: {shown}");
    }
    assert!(fs::read_to_string(host.0.join("setup-ran")).unwrap().contains(&format!("in {}", workspace.display())));
    // Control-C, where the setup's program has a child of its own.
    fs::write(host.0.join("hang"), hangs).unwrap();
    fs::remove_file(host.0.join("agent-started")).unwrap();
    let reply = host.ok(&["projects", "create", &id, "Hangs", "--agent", "codex", "--task", "Go"]);
    let terminal = integer(&reply, "terminal").to_string();
    let child = format!("sleep {hangs}");
    until(|| running(&child));
    // The row says what the Terminal does: the setup, then that it failed.
    until(|| host.ok(&["status"]).contains(&format!("{terminal}\tworking\t-\tcodex\tSetting up: pnpm install")));
    host.ok(&["write", &terminal, "\u{3}"]);
    until(|| screen(&host, &terminal).contains("Setup was stopped."));
    assert!(screen(&host, &terminal).contains("Press Return to start Codex anyway, R to run it again."), "{}", screen(&host, &terminal));
    until(|| host.ok(&["status"]).contains(&format!("{terminal}\terror\t-\tcodex\tSetup failed")));
    until(|| !running(&child));
    assert!(!host.0.join("agent-started").exists());
    fs::remove_file(host.0.join("hang")).unwrap();
    host.ok(&["write", &terminal, "R"]);
    until(|| host.0.join("agent-started").exists());
    // Control-C, where the setup is one program that ignores nothing.
    host.ok(&["projects", "setup", repo.to_str().unwrap(), "--set", &format!("sleep {sleeps}")]);
    fs::remove_file(host.0.join("agent-started")).unwrap();
    let reply = host.ok(&["projects", "create", &id, "Sleeps", "--agent", "codex", "--task", "Go"]);
    let terminal = integer(&reply, "terminal").to_string();
    let alone = format!("sleep {sleeps}");
    until(|| running(&alone));
    host.ok(&["write", &terminal, "\u{3}"]);
    until(|| screen(&host, &terminal).contains("Setup was stopped."));
    until(|| !running(&alone));
    host.ok(&["write", &terminal, "\r"]);
    until(|| host.0.join("agent-started").exists());
}

#[test]
fn in_a_terminal_the_setup_finds_what_zsh_finds_after_its_zshrc_and_control_c_ends_it() {
    in_a_terminal_with("/bin/zsh", "6047", "6048");
}

#[test]
fn in_a_terminal_the_setup_finds_what_bash_finds_after_its_bash_profile_and_control_c_ends_it() {
    in_a_terminal_with("/bin/bash", "6057", "6058");
}

/// Does what a window's button does to an item of the chat in `terminal`.
fn act(host: &Host, terminal: &str, item: &str, action: &str) {
    use std::io::{BufRead, Write};
    use std::process::Stdio;
    let mut relay = host.command(&["chat", "connect", terminal]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = relay.stdin.take().unwrap();
    let mut lines = std::io::BufReader::new(relay.stdout.take().unwrap()).lines().map_while(Result::ok);
    writeln!(input, r#"{{"hello":1,"app":"test","by":"A MacBook","last":0}}"#).unwrap();
    assert!(lines.any(|line| line.starts_with(r#"{"ready":true"#)));
    writeln!(input, r#"{{"key":"act","do":"act","id":"{item}","action":"{action}"}}"#).unwrap();
    let answer = lines.find(|line| line.contains(r#""re":"act""#)).unwrap();
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    drop(input);
    relay.wait().unwrap();
}

/// In a chat the setup is its first step, with what the person's shell
/// finds and none of what its startup file prints, the first words
/// waiting under it; Stop ends it and all it started, and the note offers
/// to run it again or start anyway.
fn in_a_chat_with(shell: &str, hangs: &str) {
    let (host, repo, id) = their_shell(shell);
    host.install("bin/claude", include_str!("../chat/claude.pl"));
    // Claude Code's own record trusts the repository, and so its worktrees.
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, repo.canonicalize().unwrap().display())).unwrap();
    fs::write(host.0.join("hang"), hangs).unwrap();
    let reply = host.ok(&["projects", "create", &id, "", "--agent", "chat:claude", "--task", "Count the frames"]);
    let terminal = integer(&reply, "terminal").to_string();
    let read = |terminal: &str| String::from_utf8_lossy(&host.run(&["chat", "read", terminal, "--json"]).stdout).into_owned();
    until(|| read(&terminal).contains("Progress: resolved 1, reused 1"));
    let running_now = read(&terminal);
    assert!(running_now.contains(r#""id":"setup","kind":"step","at":2,"verb":"run","title":"Running","what":"pnpm install --frozen-lockfile && nvmish use","state":"doing""#), "{running_now}");
    assert!(running_now.contains(r#""text":"Count the frames""#) && running_now.contains(r#""state":"waiting""#), "{running_now}");
    assert!(!running_now.contains("You said"), "{running_now}");
    // Stop ends it, the shell and the child of its program.
    let child = format!("sleep {hangs}");
    until(|| running(&child));
    until(|| host.ok(&["status"]).contains(&format!("{terminal}\tworking\t-\tclaude\tSetting up: pnpm install")));
    host.ok(&["chat", "stop", &terminal]);
    until(|| read(&terminal).contains("Setup was stopped."));
    until(|| host.ok(&["status"]).contains(&format!("{terminal}\terror\t-\tclaude\tSetup failed")));
    until(|| !running(&child));
    let stopped = read(&terminal);
    assert!(stopped.contains(r#""name":"Start Anyway""#) && stopped.contains(r#""name":"Run Again""#), "{stopped}");
    assert!(stopped.contains(r#""title":"Ran""#) && stopped.contains(r#""state":"failed""#) && !stopped.contains("You said"), "{stopped}");
    // Run Again: then the first words go.
    fs::remove_file(host.0.join("hang")).unwrap();
    act(&host, &terminal, "setup-note", "again");
    until(|| read(&terminal).contains("You said: Count the frames"));
    let done = read(&terminal);
    let workspace = PathBuf::from(field(&host.ok(&["projects", "bases", &id]), "destination")).join("count-the-frames").canonicalize().unwrap();
    assert!(done.contains("Done in 0.4s") && done.contains(&format!("nvm-like function in {}: use", workspace.display())), "{done}");
    assert!(done.contains(r#""state":"done""#) && !done.contains("setup-note"), "{done}");
    for unseen in ["says hello", "warns", "job control", "logout", "not found", "ttou"] {
        assert!(!done.contains(unseen), "{unseen}: {done}");
    }
    assert_eq!(fs::read_to_string(host.0.join("setup-ran")).unwrap().lines().count(), 2);
    // One that fails says so; Start Anyway sends the first words without it.
    fs::write(host.0.join("fail"), "").unwrap();
    let reply = host.ok(&["projects", "create", &id, "", "--agent", "chat:claude", "--task", "Count the beams"]);
    let terminal = integer(&reply, "terminal").to_string();
    until(|| read(&terminal).contains("Setup ended with 1."));
    assert!(read(&terminal).contains("ERR_PNPM_OUTDATED_LOCKFILE") && !read(&terminal).contains("You said"));
    act(&host, &terminal, "setup-note", "start");
    until(|| read(&terminal).contains("You said: Count the beams"));
}

#[test]
fn in_a_chat_the_setup_is_the_first_step_with_what_zsh_finds_and_stop_ends_it() {
    in_a_chat_with("/bin/zsh", "6067");
}

#[test]
fn in_a_chat_the_setup_is_the_first_step_with_what_bash_finds_and_stop_ends_it() {
    in_a_chat_with("/bin/bash", "6077");
}

/// A stand-in installer that says where it ran, and fails while
/// `$HOME/fail-NAME` is there.
const TOOL: &str = r#"#!/bin/sh
tool=$(basename "$0")
echo "$tool $* in $(pwd -P) root=$MOONSHIP_PROJECT_ROOT" >> "$HOME/setup-ran"
if [ -e "$HOME/fail-$tool" ]; then echo "$tool found no server"; exit 1; fi
echo "$tool is done"
"#;

/// A project of `web` and `server`, each with a setup of its own that a
/// person ticked, by stand-ins.
fn two_with_setups() -> Two {
    let two = Two::new();
    for (folder, command, program) in [(&two.web, "pnpm install", "bin/pnpm"), (&two.server, "uv sync", "bin/uv")] {
        two.host.install(program, TOOL);
        two.host.ok(&["projects", "setup", folder.to_str().unwrap(), "--set", command]);
    }
    two.host.install("bin/codex", AGENT);
    two
}

/// Where `terminal` shows `words`, wherever its lines break in them.
fn shows(host: &Host, terminal: &str, words: &str) -> Option<usize> {
    let tight = |text: &str| text.split_whitespace().collect::<String>();
    tight(&screen(host, terminal)).find(&tight(words))
}

#[test]
fn in_a_terminal_each_repositorys_setup_runs_in_its_folder_and_the_one_that_fails_is_run_again_alone() {
    let two = two_with_setups();
    let host = &two.host;
    let ran = || fs::read_to_string(host.0.join("setup-ran")).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    let create = |name: &str| integer(&two.create(name, &["--agent", "codex", "--task", "Go"]), "terminal").to_string();
    // The second fails: it is named, and R runs it again and no other.
    fs::write(host.0.join("fail-uv"), "").unwrap();
    let terminal = create("Fix login");
    let place = two.place("fix-login").canonicalize().unwrap();
    let web = format!("pnpm install in {} root={}", place.join("web").display(), two.web.display());
    let server = format!("uv sync in {} root={}", place.join("server").display(), two.server.display());
    until(|| host.ok(&["status"]).contains(&format!("{terminal}\terror\t-\tcodex\tSetup of server failed")));
    until(|| shows(host, &terminal, "Setup of server ended with 1. Press Return to start Codex anyway, R to run it again.").is_some());
    let order = ["web $ pnpm install", "pnpm is done", "server $ uv sync", "uv found no server", "Setup of server ended"].map(|words| shows(host, &terminal, words));
    assert!(order[0].is_some() && order.is_sorted(), "{order:?}: {}", screen(host, &terminal));
    assert_eq!(ran(), [web.clone(), server.clone()]);
    assert!(!host.0.join("agent-started").exists());
    fs::remove_file(host.0.join("fail-uv")).unwrap();
    host.ok(&["write", &terminal, "r"]);
    until(|| host.0.join("agent-started").exists());
    assert_eq!(ran(), [web, server.clone(), server]);
    // The agent after the last, in the repository its work starts in.
    until(|| fs::read_to_string(host.0.join("agent-started")).unwrap().ends_with("setup=3\n"));
    assert!(fs::read_to_string(host.0.join("agent-started")).unwrap().contains(&format!(" in {} ", place.join("web").display())));

    // The first fails: Return leaves it, and goes on with the second.
    fs::write(host.0.join("fail-pnpm"), "").unwrap();
    fs::remove_file(host.0.join("agent-started")).unwrap();
    let terminal = create("Other");
    until(|| shows(host, &terminal, "Setup of web ended with 1. Press Return to go on with server, R to run it again.").is_some());
    assert!(shows(host, &terminal, "uv sync").is_none() && ran().len() == 4, "{:?}", ran());
    host.ok(&["write", &terminal, "\r"]);
    until(|| host.0.join("agent-started").exists());
    assert!(shows(host, &terminal, "server $ uv sync uv is done").is_some(), "{}", screen(host, &terminal));
    assert_eq!(ran().len(), 5);
}

/// The one setup that runs where a repository joins says which it is, as the
/// project's list has it.
#[test]
fn the_setup_of_a_repository_that_joins_a_work_is_named_by_it() {
    let two = two_with_setups();
    let host = &two.host;
    // A Terminal of this lab is not told where its Core keeps things: they
    // are where a person's are.
    fs::create_dir_all(host.0.join(".local/state")).unwrap();
    std::os::unix::fs::symlink(host.0.join("state"), host.0.join(".local/state/moonship")).unwrap();
    fs::write(host.0.join("fail-uv"), "").unwrap();
    let made = two.create("Only web", &["--repositories", &two.row, "--agent", "codex", "--task", "Go"]);
    let alone = integer(&made, "terminal").to_string();
    until(|| host.0.join("agent-started").exists());
    // Its work has one repository: as it always was.
    assert!(shows(host, &alone, "$ pnpm install pnpm is done").is_some() && shows(host, &alone, "web $").is_none(), "{}", screen(host, &alone));
    let work = super::repositories::id_of(&host.ok(&["projects", "list"]), &two.place("only-web").join("web"));
    let joined = integer(&host.ok(&["projects", "join", &work, &two.other]), "terminal").to_string();
    until(|| shows(host, &joined, "Setup of server ended with 1. Press Return to start").is_some());
    assert!(shows(host, &joined, "server $ uv sync").is_some(), "{}", screen(host, &joined));
}
