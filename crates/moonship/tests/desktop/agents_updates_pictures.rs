//! Pictures of the updates of agents on the Agents page, in every state,
//! dark and light, wide and narrow, each with what the seam says of it
//! beside it; of installs on the Welcome page; and of the bar. Made by hand
//! on Linux, to be looked at.
use super::agents_updates::{comes_back, goes, goes_away, goes_so, in_all_so};
use super::versions::{at_work, claude, codex, guarded, line, open_page, row_ends, window, working};
use super::*;
use crate::stand_ins::{opencode_by_brew, pi_by_npm};
use std::time::Duration;

const WIDE: &str = "1280 800";
const NARROW: &str = "760 760";
const SMALL: &str = "480 760";

/// Where they go, and which are asked for: all, or those whose name has one
/// of the words of `UPDATES_ONLY`.
struct Pictures {
    folder: std::path::PathBuf,
    only: Option<String>,
}

impl Pictures {
    fn new() -> Pictures {
        let folder = std::path::PathBuf::from(std::env::var_os("UPDATES_PICTURES").expect("UPDATES_PICTURES"));
        std::fs::create_dir_all(&folder).unwrap();
        Pictures { folder, only: std::env::var("UPDATES_ONLY").ok() }
    }

    fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|only| only.split(',').any(|word| name.contains(word)))
    }

    fn take(&self, app: &mut App, name: &str, sizes: &[&str]) {
        if !self.wants(name) {
            return;
        }
        for size in sizes {
            app.ask(&format!("resize {size}"));
            std::thread::sleep(Duration::from_millis(300));
            for theme in ["dark", "light"] {
                app.ask(&format!("appearance {theme}"));
                std::thread::sleep(Duration::from_millis(350));
                app.ask(&format!("theme {theme}"));
                std::thread::sleep(Duration::from_millis(200));
                let name = format!("{name}-{}-{theme}", size.split(' ').next().unwrap());
                app.ask(&format!("frame {}", self.folder.join(format!("{name}.png")).display()));
                std::fs::write(self.folder.join(format!("{name}.txt")), app.scene()).unwrap();
            }
        }
        app.ask(&format!("resize {WIDE}"));
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn put(host: &Client, name: &str, words: &str) {
    std::fs::write(host.0.join(name), words).unwrap();
}

fn take_away(host: &Client, name: &str) {
    std::fs::remove_file(host.0.join(name)).unwrap();
}

#[test]
#[ignore = "takes pictures: UPDATES_PICTURES=FOLDER cargo test --test bridges -- --ignored agents_updates_pictures"]
fn another_computer_alone_that_goes_away() {
    let pictures = Pictures::new();
    let pair = Pair::new();
    furnish(&pair.there.0);
    terminal_in(&pair.there, "Orbit", "Shell");
    terminal_in(&pair.here, "Orbit", "Shell");
    let mut app = App::launch(guarded(&mut pair.here.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
    app.ask(&format!("resize {WIDE}"));
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some());
    put(&pair.there, "update-waits-codex", "");
    open_page(&mut app);
    until(|| app.scene().lines().any(|line| line.starts_with("button agents-update-all ") && line.contains("Update 4 Agents")));
    app.click("button agents-update-all local");
    goes_so(&mut app, "studio.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    goes_away(&pair);
    in_all_so(&mut app, "waits | Updating 4 agents on studio | 1 of 4 done. studio does not answer. The rest goes on there.");
    pictures.take(&mut app, "36-only-one-away", &[WIDE, NARROW, SMALL]);
}

/// A computer whose four agents are behind, each installed its own way.
fn furnish(home: &std::path::Path) {
    claude(home, "2.1.352", "2.1.360");
    codex(home, "0.178.0", "0.179.0");
    pi_by_npm(home, "1.9.0", "1.10.0");
    opencode_by_brew(home, "2.5.1", "2.6.0");
}

const BUSY: &str = "Error: A `brew upgrade opencode` process has already locked /opt/homebrew/Cellar/opencode.\nPlease wait for it to finish or terminate it to continue.\n";
const NO_RIGHTS: &str = "npm error code EACCES\nnpm error syscall rename\nnpm error path /usr/local/lib/node_modules/@earendil-works/pi-coding-agent\nnpm error dest /usr/local/lib/node_modules/@earendil-works/.pi-coding-agent-x1y2z3\nnpm error errno -13\nnpm error Error: EACCES: permission denied, rename '/usr/local/lib/node_modules/@earendil-works/pi-coding-agent'\nnpm error A complete log of this run can be found in: /home/me/.npm/_logs/2026-12-25T10_12_44_102Z-debug-0.log\n";

#[test]
#[ignore = "takes pictures: UPDATES_PICTURES=FOLDER cargo test --test bridges -- --ignored agents_updates_pictures"]
fn the_page_of_one_computer_in_each_state() {
    let pictures = Pictures::new();
    let host = Client::new();
    furnish(&host.0);
    let mut app = window(&host);
    app.ask("focus in");
    at_work(&host, "pi");
    at_work(&host, "pi");
    until(|| working(&host, "pi") == 2);
    open_page(&mut app);
    for (profile, versions) in [("local.claude", "2.1.352 → 2.1.360"), ("local.pi", "1.9.0 → 1.10.0"), ("local.opencode", "2.5.1 → 2.6.0"), ("local.codex", "0.178.0 → 0.179.0")] {
        row_ends(&mut app, profile, versions);
    }
    pictures.take(&mut app, "01-behind", &[WIDE, NARROW, SMALL]);
    // One alone, from its press to its end.
    put(&host, "update-waits-codex", "");
    app.click("button agents-update local.codex");
    goes_so(&mut app, "local.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    pictures.take(&mut app, "02-one-runs", &[WIDE, NARROW, SMALL]);
    take_away(&host, "update-waits-codex");
    in_all_so(&mut app, "updated | Codex is updated to 0.179.0 | ");
    pictures.take(&mut app, "03-one-done", &[WIDE]);
    until(|| !app.scene().contains("\nagents-going"));
    // All: one done, one that runs, one that waits, one that failed.
    put(&host, "update-fails-brew", BUSY);
    put(&host, "update-waits-brew", "");
    app.click("button agents-update-all local");
    goes_so(&mut app, "local.opencode", "turns | OpenCode | 2.5.1 → 2.6.0 | Updating to 2.6.0…");
    goes_so(&mut app, "local.claude", "updated | Claude Code | 2.1.352 → 2.1.360 | Updated");
    pictures.take(&mut app, "04-several", &[WIDE, NARROW, SMALL]);
    take_away(&host, "update-waits-brew");
    until(|| goes(&mut app, "local.opencode").starts_with("failed | "));
    pictures.take(&mut app, "05-waits-and-failed", &[WIDE, NARROW, SMALL]);
    app.click("button agents-update-output local.opencode");
    until(|| app.scene().contains("has already locked"));
    pictures.take(&mut app, "06-output", &[WIDE, NARROW]);
    app.click("button agents-printed-close local.opencode");
    // Pi's folder is another user's.
    put(&host, "update-fails-npm", NO_RIGHTS);
    app.click("button agents-update-now local.pi");
    until(|| goes(&mut app, "local.pi").starts_with("failed | "));
    pictures.take(&mut app, "07-result", &[WIDE, NARROW, SMALL]);
    app.click("button agents-updates-away");
    until(|| !app.scene().contains("\nagents-going"));
    // One that asks.
    take_away(&host, "update-fails-npm");
    put(&host, "update-asks-npm", "");
    row_ends(&mut app, "local.pi", "1.9.0 → 1.10.0");
    app.click("button agents-update local.pi");
    app.click("button agents-update-now local.pi");
    goes_so(&mut app, "local.pi", "asks | Pi | 1.9.0 → 1.10.0 | It asks “Update now? [y/N]”");
    pictures.take(&mut app, "08-asks", &[WIDE, NARROW, SMALL]);
    app.click("button agents-update-answer local.pi");
    until(|| app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Update Pi")));
    std::thread::sleep(Duration::from_millis(500));
    pictures.take(&mut app, "09-its-terminal", &[WIDE]);
}

#[test]
#[ignore = "takes pictures: UPDATES_PICTURES=FOLDER cargo test --test bridges -- --ignored agents_updates_pictures"]
fn the_installs_of_a_computer_with_no_agent() {
    let pictures = Pictures::new();
    let host = Client::new();
    crate::stand_ins::program(&host.lab().join("installs/install-claude"), "#!/bin/sh\nwhile [ -e \"$HOME/waits\" ]; do sleep 0.05; done\nif [ -e \"$HOME/asks\" ]; then printf 'Install it here? [y/N] '; read answer; fi\necho 'curl: (6) Could not resolve host: claude.ai'\nexit 6\n");
    put(&host, "waits", "");
    let mut app = window(&host);
    app.ask("command 360");
    see(&mut app, "\nwelcome-button install-claude ");
    pictures.take(&mut app, "20-welcome", &[WIDE, SMALL]);
    app.click("welcome-button install-claude");
    see(&mut app, "\nwelcome-says Claude Code: Installing…\n");
    pictures.take(&mut app, "21-welcome-installs", &[WIDE, SMALL]);
    put(&host, "asks", "");
    take_away(&host, "waits");
    see(&mut app, "\nwelcome-says Claude Code: It asks “Install it here? [y/N]”\n");
    pictures.take(&mut app, "22-welcome-asks", &[WIDE, SMALL]);
    let hidden = host.ok(&["layout"]);
    assert!(!hidden.contains("Install"), "{hidden}");
    app.click("welcome-button answer-claude");
    until(|| app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Install Claude Code")));
    app.ask("commit y");
    super::talking::press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "\nwelcome-says Claude Code: The network could not be reached.");
    pictures.take(&mut app, "23-welcome-failed", &[WIDE, SMALL]);
    app.click("welcome-button output-claude");
    until(|| app.scene().contains("\nagents-printed local.claude "));
    app.click("button agents-printed-close local.claude");
    pictures.take(&mut app, "24-no-agent", &[WIDE, NARROW, SMALL]);
}

#[test]
#[ignore = "takes pictures: UPDATES_PICTURES=FOLDER cargo test --test bridges -- --ignored agents_updates_pictures"]
fn two_computers_at_once() {
    let pictures = Pictures::new();
    let pair = Pair::new();
    furnish(&pair.here.0);
    furnish(&pair.there.0);
    std::fs::create_dir_all(pair.there.0.join("config")).unwrap();
    std::fs::write(pair.there.0.join("config/profiles"), "[claude@work]\nname = Work\n").unwrap();
    pair.here.ok(&["bridge", "add", "attic", "dev@attic"]);
    terminal_in(&pair.there, "Orbit", "Shell");
    terminal_in(&pair.here, "Orbit", "Shell");
    let mut app = App::launch(guarded(&mut pair.here.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
    app.ask(&format!("resize {WIDE}"));
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some());
    at_work(&pair.there, "pi");
    until(|| line(&mut app, "foot-updates updates ").contains(" 8 This computer: "));
    let [x, y, w, h] = rect_of(&app.scene(), "foot-updates updates ");
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    std::thread::sleep(Duration::from_millis(1200));
    pictures.take(&mut app, "29-two-in-the-bar", &[WIDE]);
    open_page(&mut app);
    until(|| app.scene().lines().any(|line| line.starts_with("button agents-update-all ") && line.contains("Update 8 Agents")));
    pictures.take(&mut app, "30-two-behind", &[WIDE, NARROW, SMALL]);
    app.menu_from("button agents-update-where local");
    pictures.take(&mut app, "31-where", &[WIDE]);
    super::sleeping::put_away(&mut app);
    for host in [&pair.here, &pair.there] {
        put(host, "update-waits-codex", "");
    }
    put(&pair.there, "update-fails-brew", BUSY);
    app.click("button agents-update-all local");
    for profile in ["studio.codex", "local.codex"] {
        goes_so(&mut app, profile, "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    }
    pictures.take(&mut app, "32-two-run", &[WIDE, NARROW, SMALL]);
    app.click("agents-tab studio");
    pictures.take(&mut app, "33-the-other", &[WIDE]);
    goes_away(&pair);
    see(&mut app, " | studio | Does not answer. Its updates go on there.\n");
    pictures.take(&mut app, "35-one-away", &[WIDE, NARROW]);
    comes_back(&pair);
    goes_so(&mut app, "studio.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    for host in [&pair.here, &pair.there] {
        take_away(host, "update-waits-codex");
    }
    until(|| goes(&mut app, "studio.opencode").starts_with("failed"));
    see(&mut app, " | Claude Code, Codex, OpenCode and Pi are updated\n");
    pictures.take(&mut app, "34-two-stand", &[WIDE, NARROW]);
}
