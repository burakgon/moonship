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
    crate::stand_ins::ready_to_run(&shell);
    std::fs::write(&program, r#"#!/bin/sh
if [ "$FROM_PROFILE" = ok ] && [ "$PPID" = "$(cat "$HOME/r/keeper.pid")" ] && [ "$PWD" = "$(cd "$HOME/Atlas" && pwd -P)" ]; then
    echo ready
else
    echo missing
fi
exec cat
"#).unwrap();
    crate::stand_ins::ready_to_run(&program);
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
    until(|| app.row("local.Atlas").is_some() && app.scene().contains("\npane 1 ") && app.scene().contains("\nprojects-ready\n"));
    app
}

fn started(host: &Client) {
    until(|| !host.ok(&["read", "2"]).trim().is_empty());
    assert_eq!(host.ok(&["read", "2"]).trim(), "ready");
}

#[test]
fn an_agent_from_the_plus_starts_with_the_shells_exports_in_the_workspaces_folder() {
    let host = Client::new();
    let mut app = window(&host, "bin");
    app.add_tab("Codex");
    see(&mut app, "\npane 2 ");
    started(&host);
}

#[test]
fn a_new_workspace_offers_an_agent_installed_only_in_nvm() {
    let host = Client::new();
    let mut app = window(&host, ".nvm/versions/node/v22.10.0/bin");
    app.click("button new-workspace");
    see(&mut app, "new-workspace page ");
    // The chip of the page's composer opens the agent picker.
    app.click("chip agent");
    see(&mut app, "\nagent-picker choose ");
    app.pick("Codex");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    app.click("button start");
    see(&mut app, "\npane 2 ");
    started(&host);
}
