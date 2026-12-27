//! What is left open while Moonship is updated on Linux: an update puts
//! another folder where the one lies that it runs from, and deletes that
//! one. What a window, or the far end of a Bridge, starts from then on is
//! the new version, and its Core still knows it for what it is.
use super::computers::{dials, runs};
use super::computers_card::says;
use super::shipping::{git_in, repository, shell_in, RETURN};
use super::talking::{self, show_chat, typed, Followed};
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
    beginning::github(&host, &["charm/gum"]);
    let installed = Installed::new(&host, |_| {});
    let mut app = installed.window(&host);
    app.ask("resize 1736 1100");
    until(|| app.row("local.Orbit").is_some());
    installed.update();
    starting::new_card(&mut app);
    beginning::take_address(&mut app, "https://github.com/charm/gum", "gum");
    // No agent is here: a Terminal waits for the folder, and starts in it.
    until(|| start_says(&mut app) == "Clone & Start");
    app.ask(starting::RETURN);
    until(|| app.row("local.gum").is_some_and(|row| row.front && row.terminal != "0"));
    let terminal = app.row("local.gum").unwrap().terminal;
    until(|| {
        host.ok(&["write", &terminal, "ls\r"]);
        host.ok(&["read", &terminal]).contains("README")
    });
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

/// The link to a computer that was updated begins anew beside the one there
/// is: a commit that waits for its hook then goes on over that, and says how
/// it went.
#[test]
fn a_commit_under_way_as_its_link_begins_anew_says_how_it_went() {
    let (pair, update) = Pair::before_an_update("0.37");
    with_a_hook(&pair.there);
    git_in(&pair.there.0.join("Orbit"), &pair.there.0, &["checkout", "-qb", "fix"]);
    let [waits, goes_on] = ["waits", "goes-on"].map(|name| pair.there.0.join(name));
    let hook = format!("#!/bin/sh\n: > '{}'\nuntil [ -e '{}' ]; do sleep 0.05; done\n", waits.display(), goes_on.display());
    install_in(&pair.there, "Orbit/.git/hooks/pre-commit", &hook);
    terminal_in(&pair.here, "Atlas", "Console");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1736 1100");
    app.back_to("studio.Orbit");
    see(&mut app, "\nship allow ");
    app.click("ship allow");
    see(&mut app, "\nship programs-allowed ");
    app.click("ship stage-all");
    see(&mut app, " Commit 1 File\n");
    app.click("ship message");
    app.ask("commit Two");
    app.ask(RETURN);
    until(|| waits.exists());
    let before = dials(&pair);
    update();
    until(|| dials(&pair).len() > before.len() && pair.here.run(&["--on", "studio", "sleep", "--quiet"]).status.success());
    // All else that was open went over to the next one long ago.
    std::thread::sleep(std::time::Duration::from_millis(900));
    std::fs::write(&goes_on, "").unwrap();
    see(&mut app, " Two | Alex");
    assert!(!app.scene().contains("\nlink ") && dials(&pair).len() == before.len() + 1, "{}", app.scene());
    assert_eq!(git_in(&pair.there.0.join("Orbit"), &pair.there.0, &["log", "--format=%s"]), "Two\nStart");
    // The window goes over too, and the link of before ends.
    until(|| !runs(before.last().unwrap()));
    app.ask("commit echo over-the-next");
    until(|| pair.there.ok(&["read", "1"]).contains("over-the-next"));
    assert!(dials(&pair).len() == before.len() + 1 && !app.scene().contains("\nlink "), "{}", app.scene());
}

/// What a person types as the link goes over arrives, also where the next one
/// takes a moment to answer.
#[test]
fn what_is_typed_as_a_link_begins_anew_arrives() {
    let (pair, update) = Pair::before_an_update("0.37");
    terminal_in(&pair.there, "Orbit", "Console");
    terminal_in(&pair.here, "Atlas", "Console");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.back_to("studio.Orbit");
    see(&mut app, "\npane 1 ");
    app.ask("commit echo over-the-first");
    until(|| pair.there.ok(&["read", "1"]).contains("over-the-first"));
    let before = dials(&pair);
    update();
    // One of before does not know what is asked here.
    until(|| pair.here.run(&["--on", "studio", "sleep", "--quiet"]).status.success());
    let next = dials(&pair).pop().unwrap();
    let tell = |how: &str| assert!(Command::new("kill").args([how, &next]).status().unwrap().success());
    tell("-STOP");
    until(|| !runs(before.last().unwrap()));
    app.ask("commit echo over-the-next");
    app.scene();
    tell("-CONT");
    until(|| pair.there.ok(&["read", "1"]).contains("over-the-next"));
    assert!(dials(&pair).len() == before.len() + 1 && !app.scene().contains("\nlink "), "{}", app.scene());
}

/// There is no moment without a link as one goes over to the next: whoever
/// asks something just then has the answer.
#[test]
fn nobody_is_turned_away_as_a_link_begins_anew() {
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    let (pair, update) = Pair::before_an_update("0.37");
    let its = |path: &PathBuf| path.extension().is_some_and(|end| end.len() == 12);
    let link = std::fs::read_dir(pair.here.0.join("r")).unwrap().map(|entry| entry.unwrap().path()).find(its).unwrap();
    let before = dials(&pair);
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while !over.load(Ordering::Relaxed) {
                    // The status of every agent there.
                    let mut asks = std::os::unix::net::UnixStream::connect(&link).unwrap();
                    asks.write_all(&[1, 0, 0, 0, 10]).unwrap();
                    let mut length = [0; 4];
                    asks.read_exact(&mut length).unwrap();
                    asks.read_exact(&mut vec![0; u32::from_le_bytes(length) as usize]).unwrap();
                }
            });
        }
        update();
        until(|| !runs(before.last().unwrap()));
        over.store(true, Ordering::Relaxed);
    });
    assert_eq!(dials(&pair).len(), before.len() + 1);
}

/// An open chat stays on the link it began on until it is closed: it is not
/// said to be lost for a moment, and nobody waits for its answer in vain.
#[test]
fn an_open_chat_goes_on_as_its_link_begins_anew() {
    let (pair, update) = Pair::before_an_update("0.37");
    let id = talking::play(&pair.there, talking::DONE);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntalk-text i5 ");
    let before = dials(&pair);
    update();
    until(|| pair.here.run(&["--on", "studio", "sleep", "--quiet"]).status.success());
    // Both hear it when that computer is asked for once more, and neither
    // takes it for its end. All else goes over meanwhile.
    for _ in 0..5 {
        pair.run(&["bridge", "connect", "studio"]);
    }
    std::thread::sleep(std::time::Duration::from_millis(900));
    assert!([&before, &dials(&pair)].iter().all(|links| runs(links.last().unwrap())) && app.scene().contains("lost no"), "{}", app.scene());
    pair.there.ok(&["chat", "send", &id, "Measure it"]);
    see(&mut app, "Measure it");
    drop(app);
    until(|| !runs(before.last().unwrap()));
    assert_eq!(dials(&pair).len(), before.len() + 1);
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
