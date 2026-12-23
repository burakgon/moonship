//! What is left open while Moonship is updated on Linux: an update puts
//! another folder where the one lies that it runs from, and deletes that
//! one. What a window, or the far end of a Bridge, starts from then on is
//! the new version, and its Core still knows it for what it is.
use super::computers_card::says;
use super::shipping::{repository, shell_in};
use super::talking::{show_chat, typed, Followed};
use super::*;
use std::path::{Path, PathBuf};

/// Moonship in a folder of its own, as Linux has it installed.
pub(super) struct Installed(PathBuf);

impl Installed {
    /// This version at `host`, and the next to put in its place; `beside`
    /// writes into each folder what ships beside the program.
    pub(super) fn new(host: &Client, beside: impl Fn(&Path)) -> Self {
        let installed = Self(host.0.join("installed"));
        for folder in [&installed.0, &installed.0.with_extension("new")] {
            std::fs::create_dir(folder).unwrap();
            let (ours, there) = (env!("CARGO_BIN_EXE_moonship"), folder.join("moonship"));
            std::fs::hard_link(ours, &there).or_else(|_| std::fs::copy(ours, &there).map(drop)).unwrap();
            beside(folder);
        }
        installed
    }

    fn program(&self) -> PathBuf {
        self.0.join("moonship")
    }

    /// The window of the version that is installed.
    pub(super) fn window(&self, host: &Client) -> App {
        let like = host.command(&["app", "--control"]);
        let mut command = Command::new(self.program());
        command.args(like.get_args());
        for (name, value) in like.get_envs() {
            if let Some(value) = value { command.env(name, value) } else { command.env_remove(name) };
        }
        let mut app = App::launch(command.env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env_remove("MOONSHIP_DRAW"));
        app.ask("resize 1280 800");
        app
    }

    /// The update.
    pub(super) fn update(&self) {
        let old = self.0.with_extension("old");
        std::fs::rename(&self.0, &old).unwrap();
        std::fs::rename(self.0.with_extension("new"), &self.0).unwrap();
        std::fs::remove_dir_all(&old).unwrap();
    }
}

/// Claude Code in a Terminal of `host`'s folder Orbit, which answered once,
/// and the chat's socket: nothing serves it before a window asks.
fn claude_in_a_terminal(host: &Client) -> (String, Followed) {
    let (id, say) = typed(host, "claude", include_str!("../chat/claude.pl"));
    say("claude", "Stand-in Claude Code in a terminal");
    say("begun in a terminal", "answered");
    let socket = host.0.join(format!("r/chat/{id}.sock"));
    assert!(!socket.exists());
    (id, Followed(socket))
}

/// A repository with a change and a hook of its own that nobody allowed, and
/// a shell there.
fn with_a_hook(host: &Client) {
    let folder = repository(host, "Orbit");
    std::fs::write(folder.join("README.md"), "two\n").unwrap();
    install_in(host, "Orbit/.git/hooks/pre-commit", "#!/bin/sh\nexit 0\n");
    shell_in(host, &folder);
    host.ok(&["focus", "1"]);
}

#[test]
fn a_window_left_open_over_an_update_clones_a_project() {
    let host = Client::new();
    let orbit = repository(&host, "Orbit");
    host.ok(&["projects", "add", orbit.to_str().unwrap()]);
    let installed = Installed::new(&host, |_| {});
    let mut app = installed.window(&host);
    app.ask("resize 1736 1100");
    until(|| app.row("local.Orbit").is_some());
    installed.update();
    app.ask("settings projects");
    app.click("button projects-add");
    app.click("projects-choice mode-address");
    app.click("projects-field address");
    app.ask(&format!("paste {}", orbit.display()));
    app.click("button projects-clone");
    see(&mut app, " done | Cloned into ~/");
}

#[test]
fn a_window_left_open_over_an_update_shows_an_agents_terminal_as_a_chat() {
    let host = Client::new();
    let (_, _followed) = claude_in_a_terminal(&host);
    let installed = Installed::new(&host, |_| {});
    let mut app = installed.window(&host);
    see(&mut app, "\nbutton show-chat ");
    installed.update();
    show_chat(&mut app, "Terminal answer to: begun in a terminal");
}

#[test]
fn a_window_left_open_over_an_update_connects_a_computer() {
    let pair = Pair::new();
    pair.here.ok(&["open", "--", "cat"]);
    pair.here.ok(&["bridge", "disconnect", "studio"]);
    let installed = Installed::new(&pair.here, |_| {});
    let mut app = installed.window(&pair.here);
    see(&mut app, "\npane 1 ");
    installed.update();
    app.click("button computers");
    app.choose("Computers and Phones…");
    app.click("computers-button studio");
    says(&mut app, "computers-row studio", "online | studio | Online");
}

/// The command is a link to the program that runs, and is known by it.
#[test]
fn a_window_left_open_over_an_update_installs_the_command_and_knows_it() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let installed = Installed::new(&host, |_| {});
    let mut app = installed.window(&host);
    see(&mut app, "\npane 1 ");
    installed.update();
    app.ask("command 360");
    app.click("welcome-step command");
    app.click("welcome-button install-command");
    see(&mut app, "~/.local/bin/moonship, a link to this Moonship.");
    assert_eq!(std::fs::read_link(host.0.join(".local/bin/moonship")).unwrap(), installed.program().canonicalize().unwrap());
}

/// Only a window allows what a repository's own hooks run, and the Core
/// knows one by its program.
#[test]
fn a_window_left_open_over_an_update_still_allows_a_repositorys_hooks() {
    let host = Client::new();
    with_a_hook(&host);
    let installed = Installed::new(&host, |_| {});
    let mut app = installed.window(&host);
    see(&mut app, "\nship allow ");
    installed.update();
    app.click("ship allow");
    see(&mut app, "\nship programs-allowed ");
}

/// The far end of a Bridge lives as long as its connection, over an update
/// of its computer too: a window here has a chat, a clone and its hooks
/// there as before.
#[test]
fn a_computer_updated_while_it_is_connected_still_does_what_a_window_here_asks() {
    let pair = Pair::new();
    let installed = Installed::new(&pair.there, |_| {});
    // Connected again, to the one installed.
    let ssh = pair.here.0.join("ssh");
    let script = std::fs::read_to_string(&ssh).unwrap();
    std::fs::write(&ssh, script.replace(env!("CARGO_BIN_EXE_moonship"), installed.program().to_str().unwrap())).unwrap();
    crate::stand_ins::ready_to_run(&ssh);
    pair.run(&["bridge", "disconnect", "studio"]);
    pair.run(&["bridge", "connect", "studio"]);
    with_a_hook(&pair.there);
    let (id, _followed) = claude_in_a_terminal(&pair.there);
    terminal_in(&pair.here, "Atlas", "Console");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.back_to("studio.Orbit");
    see(&mut app, "\nship allow ");
    installed.update();
    app.click("ship allow");
    see(&mut app, "\nship programs-allowed ");
    app.click(&format!("agent studio.{id}"));
    show_chat(&mut app, "Terminal answer to: begun in a terminal");
    pair.run(&["--on", "studio", "projects", "clone", pair.there.0.join("Orbit").to_str().unwrap(), "~/clones"]);
    until(|| pair.there.0.join("clones/Orbit/README.md").exists());
}
