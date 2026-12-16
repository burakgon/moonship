//! A hidden window, the real Keeper and a shell outside the POSIX list.
use super::*;
use std::os::unix::fs::PermissionsExt;

fn window(host: &Client, bin: &str) -> App {
    let folder = host.0.join("Atlas");
    std::fs::create_dir(&folder).unwrap();
    let shell = host.0.join("fish");
    let program = host.0.join(bin).join("codex");
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::write(&shell, r#"#!/bin/sh
echo banner
export FROM_PROFILE=ok
exec /bin/bash --norc --noprofile "$@"
"#).unwrap();
    std::fs::write(&program, r#"#!/bin/sh
if [ "$FROM_PROFILE" = ok ] && [ "$PPID" = "$(cat "$HOME/r/keeper.pid")" ] && [ "$PWD" = "$(cd "$HOME/Atlas" && pwd -P)" ]; then
    echo ready
else
    echo missing
fi
exec cat
"#).unwrap();
    for path in [&shell, &program] {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let command = |args: &[&str]| {
        let mut c = host.command(args);
        c.current_dir(&folder).env("SHELL", &shell).env("PATH", format!("{}/bin:/usr/bin:/bin", host.0.display()));
        c
    };
    assert!(command(&["open", "--", "cat"]).output().unwrap().status.success());
    let mut app = App::launch(&mut command(&["app", "--control"]));
    app.ask("resize 1100 700");
    until(|| app.scene().contains("project-row Atlas ") && app.scene().contains("pane 1 "));
    app
}

fn started(host: &Client) {
    until(|| !host.ok(&["read", "2"]).trim().is_empty());
    assert_eq!(host.ok(&["read", "2"]).trim(), "ready");
}

#[test]
fn an_agent_tab_starts_with_the_shell_exports_in_the_openers_folder() {
    let host = Client::new();
    let mut app = window(&host, "bin");
    app.ask("agent-tab");
    until(|| app.scene().contains("inbox choose codex "));
    app.click("inbox choose codex");
    app.click("inbox starttab");
    until(|| app.scene().contains("pane 2 "));
    started(&host);
}

#[test]
fn an_interactive_helper_gets_the_profile_without_a_shell_on_the_pty() {
    let host = Client::new();
    let mut app = window(&host, "bin");
    app.right_click("button 1.new-helper");
    app.ask("context-choose Codex");
    until(|| app.scene().contains("popup 2 "));
    started(&host);
}

#[test]
fn open_with_offers_an_agent_installed_only_in_nvm() {
    let host = Client::new();
    let mut app = window(&host, ".nvm/versions/node/v22.10.0/bin");
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-shared "));
    app.click("workspace program");
    app.click("workspace use 1");
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    started(&host);
}
