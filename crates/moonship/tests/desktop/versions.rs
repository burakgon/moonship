//! The Agents page tells which version of its agent each profile runs and
//! the newest, and brings it up to date in a Terminal the person sees, on
//! the profile's own computer. Stand-ins take the agents' places, a folder
//! the addresses' (`MOONSHIP_AGENT_RELEASES`), and a proxy that is not
//! there the network's, which nothing here may ask.
use super::*;
use crate::stand_ins::{link, program, release, updatable};
use std::path::Path;

const ESCAPE: u16 = 0x35;

/// `command`, which reaches no network: any address it asks fails.
fn guarded(command: &mut std::process::Command) -> &mut std::process::Command {
    for proxy in ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
        command.env(proxy, "http://127.0.0.1:9");
    }
    command.env_remove("no_proxy").env_remove("NO_PROXY")
}

/// Codex by its own installer in `home` at `version`, which updates itself
/// to `next`, the newest its address tells.
fn codex(home: &Path, version: &str, next: &str) {
    let folder = format!("{version}-aarch64-apple-darwin");
    let file = home.join(format!(".codex/packages/standalone/releases/{folder}/bin/codex"));
    updatable(&file, &format!("codex-cli {version}"), version, next, "exit 3");
    link(&home.join(".codex/packages/standalone/current"), Path::new(&format!("releases/{folder}")));
    link(&home.join(".local/bin/codex"), &home.join(".codex/packages/standalone/current/bin/codex"));
    release(&home.join("releases"), "releases.openai.com/codex/channels/latest", &format!(r#"{{"tag_name":"rust-v{next}","name":"{next}","assets":[]}}"#));
}

/// Claude Code by its own installer in `home` at `version`, which updates
/// itself to `next`, the newest its address tells; asked anything else, it
/// tells what its plan has left.
fn claude(home: &Path, version: &str, next: &str) {
    program(&home.join("usage-claude.sh"), include_str!("../usage/claude.sh"));
    let file = home.join(format!(".local/share/claude/versions/{version}"));
    updatable(&file, &format!("{version} (Claude Code)"), version, next, &format!("exec /bin/sh '{}' \"$@\"", home.join("usage-claude.sh").display()));
    link(&home.join(".local/bin/claude"), &file);
    release(&home.join("releases"), "downloads.claude.ai/claude-code-releases/latest", &format!("{next}\n"));
}

/// Pi by npm in a prefix of its own that has no npm: its command is the
/// person's to run.
fn pi(home: &Path) {
    let cli = home.join("npm/lib/node_modules/@earendil-works/pi-coding-agent/dist/cli.js");
    program(&cli, "#!/bin/sh\n[ \"$1\" = --version ] && echo 1.9.0\n");
    link(&home.join(".local/bin/pi"), &cli);
    release(&home.join("releases"), "registry.npmjs.org/@earendil-works/pi-coding-agent/latest", r#"{"name":"@earendil-works/pi-coding-agent","version":"1.10.0"}"#);
}

/// A window on this computer, whose Core and window reach no network, with
/// a Terminal in front.
fn window(host: &Client) -> App {
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let out = guarded(&mut host.command(&["open", "--", "cat"])).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = App::launch(guarded(&mut host.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())));
    app.ask("resize 1280 800");
    until(|| app.scene().contains("\npane 1 "));
    app
}

/// Opens the Agents page from the start card's last row.
#[track_caller]
fn open_page(app: &mut App) {
    until(|| !app.new_tab().is_empty());
    // Its list ends in Agents… once the computer has told its profiles.
    see(app, "\nbutton picker-agents ");
    app.click("button picker-agents");
    see(app, "\nagents page ");
}

/// The line of the window's scene that begins so.
fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

/// Waits until the row of `profile` (`local.codex`) says its version so,
/// after its plan where it tells one, and chooses it: its version and what
/// can be done with it stand at the top of the page's detail.
#[track_caller]
fn row_ends(app: &mut App, profile: &str, version: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    let says = |line: &str| line.split(" | ").nth(2).is_some_and(|second| second == version || second.ends_with(&format!(" · {version}")));
    while !says(&line(app, &format!("agents-account {profile} "))) {
        assert!(std::time::Instant::now() < deadline, "{profile} never says {version:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    if !line(app, &format!("agents-account {profile} ")).contains(" chosen") {
        app.click(&format!("agents-account {profile}"));
        until(|| line(app, &format!("agents-account {profile} ")).contains(" chosen"));
    }
}

/// What the top of the detail says of the version of the chosen `profile`
/// and its state, as `0.178.0 | 0.179.0 is out`.
fn version_of(app: &mut App, profile: &str) -> String {
    line(app, &format!("agents-version {profile} ")).split_once(" | ").map(|(_, said)| said.to_owned()).unwrap_or_default()
}

/// The ids of the tabs, from the left.
fn tabs(host: &Client) -> Vec<String> {
    host.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).map(str::to_owned).collect()
}

/// Every address kept answered when it was last asked: none asked the
/// network, which the proxy keeps from answering. And there was one.
fn answered(host: &Client) {
    let kept: Vec<_> = std::fs::read_dir(host.0.join("r/versions")).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with('n')).collect();
    assert!(!kept.is_empty());
    for file in kept {
        let text = std::fs::read_to_string(file.path()).unwrap();
        assert!(text.lines().nth(1).is_some_and(|told| told.ends_with('\t')), "{text}");
    }
}

/// What the Terminal `id` shows, its rows joined.
fn screen(host: &Client, id: &str) -> String {
    host.ok(&["read", id])
}

/// Waits until the Terminal `id` shows `words`.
#[track_caller]
fn shows(host: &Client, id: &str, words: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !screen(host, id).contains(words) {
        assert!(std::time::Instant::now() < deadline, "{id} never shows {words:?}: {}", screen(host, id));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// The new tab that pressing `button` opened, once the page went and the
/// tab is in front with `name`.
#[track_caller]
fn opened(app: &mut App, host: &Client, button: &str, name: &str) -> String {
    let before = tabs(host);
    app.click(button);
    until(|| tabs(host).len() == before.len() + 1);
    let id = tabs(host).into_iter().find(|id| !before.contains(id)).unwrap();
    until(|| !app.scene().contains("\nagents page ") && app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(&format!(" front {name}"))));
    assert!(host.ok(&["layout"]).lines().any(|line| line == format!("focus {id}")), "{}", host.ok(&["layout"]));
    id
}

/// What the stand-ins wrote down of their updates.
fn updates(home: &Path) -> Vec<String> {
    std::fs::read_to_string(home.join("versions.log")).unwrap_or_default().lines().filter(|line| line.split(' ').nth(1) == Some("update")).map(str::to_owned).collect()
}

#[test]
fn a_row_that_is_behind_is_updated_in_a_terminal_in_front_and_then_tells_the_new_version() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    assert_eq!(version_of(&mut app, "local.codex"), "0.178.0 | 0.179.0 is out", "{}", app.scene());
    // Pressed, it does what Open to Sign In does: the page goes, and the
    // Terminal that updates it opens in front, named for it.
    // Its updater asks before it updates.
    std::fs::write(host.0.join("update-asks"), "").unwrap();
    let id = opened(&mut app, &host, "button agents-update local.codex", "Update Codex");
    shows(&host, &id, "Update now? [y/N]");
    // While it runs, the page says so in the button's place.
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 · Updating…");
    until(|| version_of(&mut app, "local.codex") == "0.178.0 | Updating…");
    assert!(!app.scene().contains("\nbutton agents-update local.codex "), "{}", app.scene());
    // Once the update ended, the page that stayed open tells what it
    // brought, though its Terminal still waits for Return.
    host.ok(&["write", &id, "y\r"]);
    shows(&host, &id, "Press Return to close.");
    assert!(screen(&host, &id).contains("Codex is now 0.179.0."), "{}", screen(&host, &id));
    row_ends(&mut app, "local.codex", "0.179.0");
    assert!(!version_of(&mut app, "local.codex").contains("Updating…") && !app.scene().contains("button agents-update local.codex"), "{}", app.scene());
    // Asked again while it is open, it is told what was kept: the agent is
    // not asked its version again and again.
    let asked = || std::fs::read_to_string(host.0.join("versions.log")).unwrap_or_default().lines().filter(|line| line.split(' ').nth(1) == Some("--version")).count();
    let before = asked();
    std::thread::sleep(std::time::Duration::from_secs(7));
    assert_eq!(asked(), before);
    // Opened again, the Terminal still waiting: the same.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.179.0");
    assert!(!version_of(&mut app, "local.codex").contains("Updating…"), "{}", app.scene());
    // Ended, and the page opened again: the same.
    host.ok(&["write", &id, "\r"]);
    host.run(&["wait", &id]);
    row_ends(&mut app, "local.codex", "0.179.0");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.179.0");
    assert!(!version_of(&mut app, "local.codex").contains("Updating…"), "{}", app.scene());
    assert_eq!(updates(&host.0), [format!("codex update codex={}/.codex note=none", host.0.display())]);
    answered(&host);
}

#[test]
fn an_update_that_failed_is_over_while_its_terminal_still_waits_for_return() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    app.ask("focus in");
    bar_says(&mut app, Some((1, "Codex 0.178.0 → 0.179.0")));
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    std::fs::write(host.0.join("update-asks"), "").unwrap();
    std::fs::write(host.0.join("update-fails"), "").unwrap();
    let id = opened(&mut app, &host, "button agents-update local.codex", "Update Codex");
    shows(&host, &id, "Update now? [y/N]");
    bar_says(&mut app, None);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 · Updating…");
    // Its updater fails. The Terminal tells so and waits for Return, but
    // the update is over: the row is behind again with its button, and the
    // bar counts it again, while the Terminal stays open.
    host.ok(&["write", &id, "y\r"]);
    shows(&host, &id, "Press Return to close.");
    assert!(screen(&host, &id).contains("The update did not finish (exit 1)."), "{}", screen(&host, &id));
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    see(&mut app, "\nbutton agents-update local.codex ");
    assert!(!version_of(&mut app, "local.codex").contains("Updating…"), "{}", app.scene());
    bar_says(&mut app, Some((1, "Codex 0.178.0 → 0.179.0")));
    assert!(tabs(&host).contains(&id), "{:?}", tabs(&host));
    host.ok(&["write", &id, "\r"]);
    host.run(&["wait", &id]);
    assert_eq!(updates(&host.0), [format!("codex update codex={}/.codex note=none", host.0.display())]);
    answered(&host);
}

#[test]
fn a_command_that_is_the_persons_is_copied_as_it_is_told() {
    let host = Client::new();
    pi(&host.0);
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.pi", "1.9.0 → 1.10.0");
    see(&mut app, "\nbutton agents-copy local.pi ");
    assert!(!app.scene().contains("button agents-update local.pi"), "{}", app.scene());
    let told = host.ok(&["agents", "versions", "--json", "pi"]);
    let command = told.split("\"command\":\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_owned();
    assert!(command.starts_with("npm install -g --prefix "), "{told}");
    app.click("button agents-copy local.pi");
    assert!(line(&mut app, "button agents-copy local.pi ").contains(" copied "), "{}", app.scene());
    assert_eq!(app.ask("pasteboard").trim(), format!("ok {command}"));
    // A moment later it reads as it did, and nothing was run.
    until(|| !line(&mut app, "button agents-copy local.pi ").contains(" copied "));
    assert!(tabs(&host).len() == 1 && updates(&host.0).is_empty());
    answered(&host);
}

#[test]
fn update_all_brings_each_program_up_to_date_once_in_one_tab() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    codex(&host.0, "0.178.0", "0.179.0");
    // A second profile of Claude Code runs the same program.
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "[claude@work]\nname = Work\n").unwrap();
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.claude", "2.1.352 → 2.1.360");
    row_ends(&mut app, "local.claude@work", "2.1.352 → 2.1.360");
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    let id = opened(&mut app, &host, "button agents-update-all local", "Update Claude Code and Codex");
    shows(&host, &id, "Press Return to close.");
    let shown = screen(&host, &id);
    assert!(shown.contains("Claude Code is now 2.1.360.") && shown.contains("Codex is now 0.179.0."), "{shown}");
    assert_eq!(updates(&host.0), ["claude update codex=none note=none".to_owned(), format!("codex update codex={}/.codex note=none", host.0.display())]);
    host.ok(&["write", &id, "\r"]);
    assert!(host.run(&["wait", &id]).status.success());
    open_page(&mut app);
    row_ends(&mut app, "local.claude", "2.1.360");
    row_ends(&mut app, "local.claude@work", "2.1.360");
    row_ends(&mut app, "local.codex", "0.179.0");
    assert!(!app.scene().contains("button agents-update"), "{}", app.scene());
    answered(&host);
}

#[test]
fn agents_at_work_are_told_of_and_an_update_starts_only_when_the_person_says_so() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    // Two Codex agents at work in Terminals of this computer.
    for _ in 0..2 {
        let script = "printf '\\033]7501;state=working:app=codex\\007'; exec cat";
        guarded(&mut host.command(&["open", "--", "/bin/sh", "-c", script])).output().unwrap();
    }
    until(|| host.ok(&["status"]).lines().filter(|line| line.contains("\tworking\t-\tcodex\t")).count() == 2);
    let before = tabs(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    app.click("button agents-update local.codex");
    see(&mut app, "\nupdate card ");
    assert!(line(&mut app, "update card ").ends_with(" Update Codex now?"), "{}", app.scene());
    let place = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    see(&mut app, &format!("\nupdate-says Busy 2 Codex agents are at work on {place}.\n"));
    // Cancel starts nothing, and the page stays.
    app.click("update cancel");
    until(|| !app.scene().contains("\nupdate card "));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(tabs(&host), before);
    see(&mut app, "\nagents page ");
    // Update starts it.
    app.click("button agents-update local.codex");
    see(&mut app, "\nupdate card ");
    let id = opened(&mut app, &host, "update confirm", "Update Codex");
    shows(&host, &id, "Press Return to close.");
    assert_eq!(updates(&host.0), [format!("codex update codex={}/.codex note=none", host.0.display())]);
    // The window asked once: its Terminal neither asks again nor refuses.
    let said = screen(&host, &id);
    assert!(said.contains("Codex is now 0.179.0.") && !said.contains("at work") && !said.contains("--anyway"), "{said}");
    answered(&host);
}

/// Starts on `host` a Terminal whose agent of `app` tells it works.
fn at_work(host: &Client, app: &str) {
    let script = format!("printf '\\033]7501;state=working:app={app}\\007'; exec cat");
    let out = guarded(&mut host.command(&["open", "--", "/bin/sh", "-c", &script])).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// How many agents of `app` work on `host`, as it tells.
fn working(host: &Client, app: &str) -> usize {
    host.ok(&["status"]).lines().filter(|line| line.contains(&format!("\tworking\t-\t{app}\t"))).count()
}

#[test]
fn an_agent_that_began_to_work_since_the_page_opened_is_told_of_when_update_is_pressed() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    // Read with none at work; one begins after.
    at_work(&host, "codex");
    until(|| working(&host, "codex") == 1);
    see(&mut app, "\nagents page ");
    let before = tabs(&host);
    // Pressed, it waits for that reading, here held a moment while the
    // window wakes for other things.
    std::fs::write(host.0.join("version-waits"), "").unwrap();
    read_anew(&host.0.join(".codex/packages/standalone/releases/0.178.0-aarch64-apple-darwin/bin/codex"));
    app.click("button agents-update local.codex");
    assert!(line(&mut app, "button agents-update local.codex ").contains(" pressed"), "{}", app.scene());
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(line(&mut app, "button agents-update local.codex ").contains(" pressed"), "{}", app.scene());
    std::fs::remove_file(host.0.join("version-waits")).unwrap();
    let place = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    see(&mut app, &format!("\nupdate-says Busy 1 Codex agent is at work on {place}.\n"));
    assert!(line(&mut app, "update card ").ends_with(" Update Codex now?"), "{}", app.scene());
    app.click("update cancel");
    until(|| !app.scene().contains("\nupdate card "));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(tabs(&host), before);
    assert!(updates(&host.0).is_empty(), "{:?}", updates(&host.0));
    answered(&host);
}

/// Changes the file of the agent at `file`, so that its version is read
/// anew, from its program: the stand-in holds that answer while
/// `version-waits` is in its home.
fn read_anew(file: &Path) {
    let out = std::process::Command::new("/usr/bin/touch").arg(file).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn update_waits_two_seconds_at_most_for_who_is_at_work_and_is_pressed_once() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    // The reading Update asks as it is pressed does not end.
    std::fs::write(host.0.join("version-waits"), "").unwrap();
    read_anew(&host.0.join(".codex/packages/standalone/releases/0.178.0-aarch64-apple-darwin/bin/codex"));
    let before = tabs(&host);
    app.click("button agents-update local.codex");
    // Meanwhile it looks pressed, and pressed again it does nothing more.
    assert!(line(&mut app, "button agents-update local.codex ").contains(" pressed"), "{}", app.scene());
    app.click("button agents-update local.codex");
    // After two seconds it goes on with what was read last: none at work.
    until(|| tabs(&host).len() == before.len() + 1);
    until(|| !app.scene().contains("\nagents page ") && app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Update Codex")));
    assert!(host.0.join("version-waits").exists());
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(tabs(&host).len(), before.len() + 1);
    std::fs::remove_file(host.0.join("version-waits")).unwrap();
}

#[test]
fn an_update_pressed_goes_with_the_page() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    std::fs::write(host.0.join("version-waits"), "").unwrap();
    read_anew(&host.0.join(".codex/packages/standalone/releases/0.178.0-aarch64-apple-darwin/bin/codex"));
    let before = tabs(&host);
    app.click("button agents-update local.codex");
    assert!(line(&mut app, "button agents-update local.codex ").contains(" pressed"), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    // Its two seconds pass: nothing opens, nothing asks.
    std::thread::sleep(std::time::Duration::from_millis(2600));
    assert_eq!(tabs(&host), before);
    assert!(!app.scene().contains("\nupdate card "), "{}", app.scene());
    std::fs::remove_file(host.0.join("version-waits")).unwrap();
    assert!(updates(&host.0).is_empty(), "{:?}", updates(&host.0));
}

#[test]
fn a_terminal_the_person_named_for_an_update_updates_nothing() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    let shell = tabs(&host)[0].clone();
    host.ok(&["rename", &shell, "Update Codex"]);
    until(|| app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" Update Codex")));
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    see(&mut app, "\nbutton agents-update local.codex ");
    assert!(!version_of(&mut app, "local.codex").contains("Updating…"), "{}", app.scene());
}

#[test]
fn a_computer_with_no_agent_says_so_and_offers_no_profile_to_add() {
    let host = Client::new();
    let mut app = window(&host);
    open_page(&mut app);
    let place = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    see(&mut app, &format!("\nagents-none local | No agent was found on {place}.\n"));
    assert!(!app.scene().contains("button agents-add") && !app.scene().contains("\nagents-account "), "{}", app.scene());
    // Its file of profiles is there to be opened still.
    see(&mut app, "\nbutton agents-more ");
}

#[test]
fn another_computer_tells_its_versions_and_updates_there_and_an_earlier_one_is_asked_none() {
    let pair = Pair::new();
    codex(&pair.there.0, "0.178.0", "0.179.0");
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::launch(guarded(&mut pair.here.command(&["--on", "studio", "app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    open_page(&mut app);
    row_ends(&mut app, "studio.codex", "0.178.0 → 0.179.0");
    // An agent there begins to work after the page read none: pressed,
    // Update asks, in that computer's name.
    at_work(&pair.there, "codex");
    until(|| working(&pair.there, "codex") == 1);
    let before = tabs(&pair.there);
    app.click("button agents-update studio.codex");
    see(&mut app, "\nupdate-says Busy 1 Codex agent is at work on studio.\n");
    assert!(line(&mut app, "update card ").ends_with(" Update Codex now?"), "{}", app.scene());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(tabs(&pair.there), before);
    // Its Terminal opens there, in front.
    app.click("update confirm");
    until(|| tabs(&pair.there).len() == before.len() + 1);
    let id = tabs(&pair.there).into_iter().find(|id| !before.contains(id)).unwrap();
    until(|| !app.scene().contains("\nagents page ") && app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Update Codex")));
    shows(&pair.there, &id, "Press Return to close.");
    assert!(screen(&pair.there, &id).contains("Codex is now 0.179.0."), "{}", screen(&pair.there, &id));
    assert_eq!(updates(&pair.there.0), [format!("codex update codex={}/.codex note=none", pair.there.0.display())]);
    assert!(tabs(&pair.here).is_empty() && updates(&pair.here.0).is_empty());
    answered(&pair.there);
    drop(app);

    // One of before 0.26 shows its rows as they were, and is asked none.
    let pair = Pair::earlier("0.25");
    codex(&pair.there.0, "0.178.0", "0.179.0");
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    open_page(&mut app);
    row_ends(&mut app, "studio.codex", "");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(line(&mut app, "agents-account studio.codex ").ends_with(" | Codex |  | ") && !app.scene().contains("agents-version studio."), "{}", app.scene());
    assert!(!pair.here.0.join("asked-of-earlier").exists(), "{:?}", std::fs::read_to_string(pair.here.0.join("asked-of-earlier")));
}

#[test]
fn with_agent_updates_off_a_row_tells_its_version_alone_and_no_address_is_asked() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "agent-updates = off\n").unwrap();
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0");
    assert!(!app.scene().contains("button agents-update"), "{}", app.scene());
    let kept = std::fs::read_dir(host.0.join("r/versions")).map(|dir| dir.flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with('n')).count()).unwrap_or(0);
    assert_eq!(kept, 0);
}

/// The rectangle a line of the scene that begins so tells, if any.
fn place(scene: &str, start: &str) -> Option<[i32; 4]> {
    let line = scene.lines().find(|line| line.starts_with(start))?;
    let numbers: Vec<i32> = line[start.len()..].split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    Some([numbers[0], numbers[1], numbers[2], numbers[3]])
}

/// Whether the row of `profile` and the parts of its detail that have a
/// place lie apart from each other and within the page. Its name and its
/// model may stand under the page's foot, where the wheel brings them up;
/// all else is in sight before anything is scrolled.
#[track_caller]
fn apart(scene: &str, profile: &str) {
    let page = place(scene, "agents page ").unwrap();
    let parts: Vec<(&str, [i32; 4])> = ["agents-account", "agents-version", "button agents-sign-in", "button agents-update", "button agents-copy", "agents-field name", "agents-select model"]
        .into_iter()
        .filter_map(|kind| Some((kind, place(scene, &format!("{kind} {profile} ")).or_else(|| place(scene, &format!("{kind} ")))?)))
        .filter(|(_, r)| r[2] > 0)
        .collect();
    assert!(parts.len() >= 4 && parts.iter().any(|(kind, _)| *kind == "agents-version"), "{scene}");
    for (at, (kind, r)) in parts.iter().enumerate() {
        assert!(r[0] >= page[0] && r[1] >= page[1] && r[0] + r[2] <= page[0] + page[2], "{kind} out of the page: {scene}");
        let further = matches!(*kind, "agents-field name" | "agents-select model");
        assert!(further || r[1] + r[3] <= page[1] + page[3], "{kind} not in sight: {scene}");
        for (other, o) in &parts[at + 1..] {
            let clear = r[0] + r[2] <= o[0] || o[0] + o[2] <= r[0] || r[1] + r[3] <= o[1] || o[1] + o[3] <= r[1];
            assert!(clear, "{kind} {r:?} and {other} {o:?} overlap: {scene}");
        }
    }
}

#[test]
fn the_version_and_its_button_stay_whole_and_nothing_overlaps_on_the_narrowest_page() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.claude", "2.1.352 → 2.1.360");
    until(|| line(&mut app, "agents-account local.claude ").contains(" | Claude Code | Max · 2.1.352 → 2.1.360 | "));
    apart(&app.scene(), "local.claude");
    for size in ["480 700", "320 700"] {
        app.ask(&format!("resize {size}"));
        let width: i32 = size.split(' ').next().unwrap().parse().unwrap();
        until(|| place(&app.scene(), "agents page ").is_some_and(|page| page[2] <= 2 * width));
        let scene = app.scene();
        apart(&scene, "local.claude");
        // The version and its button, whole: the newest said apart, or
        // after an arrow as the list says it where there is no room.
        let said = version_of(&mut app, "local.claude");
        assert!(said == "2.1.352 | 2.1.360 is out" || said == "2.1.352 → 2.1.360 | ", "{said:?} {scene}");
        see(&mut app, "\nbutton agents-update local.claude ");
    }
    // The model stands under the foot of the narrowest page, and the wheel
    // brings it up whole.
    let page = place(&app.scene(), "agents page ").unwrap();
    let whole = |app: &mut App| place(&app.scene(), "agents-select model ").is_some_and(|r| r[1] >= page[1] && r[1] + r[3] <= page[1] + page[3]);
    assert!(!whole(&mut app), "{}", app.scene());
    app.ask(&format!("wheel {} {} -8", page[0] + page[2] - 60, page[1] + page[3] - 100));
    until(|| whole(&mut app));
    answered(&host);
}

/// What the bar at the window's bottom says of the updates of the computer
/// in front: how many, and what each would change; none where it says none.
fn bar_updates(app: &mut App) -> Option<(usize, String)> {
    let line = line(app, "foot-updates updates ");
    let said = line.strip_prefix("foot-updates updates ")?.splitn(5, ' ').nth(4)?.to_owned();
    let (count, tip) = said.split_once(' ')?;
    Some((count.parse().ok()?, tip.to_owned()))
}

/// Waits until the bar says that of the updates.
#[track_caller]
fn bar_says(app: &mut App, said: Option<(usize, &str)>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while bar_updates(app).as_ref().map(|(count, tip)| (*count, tip.as_str())) != said {
        assert!(std::time::Instant::now() < deadline, "the bar never says {said:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// How often the stand-ins in `home` were asked their version.
fn asked_versions(home: &Path) -> usize {
    std::fs::read_to_string(home.join("versions.log")).unwrap_or_default().lines().filter(|line| line.split(' ').nth(1) == Some("--version")).count()
}

#[test]
fn the_bar_counts_each_program_behind_once_tells_what_would_change_and_follows_an_update_to_its_end() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    codex(&host.0, "0.178.0", "0.179.0");
    // Pi is behind too, but its command is the person's to run: Update All
    // brings it not, and the bar counts it not.
    pi(&host.0);
    // A second profile of Claude Code runs the same program: one update.
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "[claude@work]\nname = Work\n").unwrap();
    let mut app = window(&host);
    app.ask("focus in");
    bar_says(&mut app, Some((2, "Claude Code 2.1.352 → 2.1.360, Codex 0.178.0 → 0.179.0")));
    // All three profiles read, still two.
    until(|| asked_versions(&host.0) >= 2);
    std::thread::sleep(std::time::Duration::from_secs(1));
    bar_says(&mut app, Some((2, "Claude Code 2.1.352 → 2.1.360, Codex 0.178.0 → 0.179.0")));
    // As "2 servers" says it, with the same ink, and the same tip.
    let rect = rect_of(&app.scene(), "foot-updates updates ");
    assert_eq!((rect[1], rect[3]), (1544, 52));
    app.ask(&format!("mouse move 0 {} {}", rect[0] + rect[2] / 2, rect[1] + rect[3] / 2));
    assert_eq!(app.ask("tip").trim(), "ok Claude Code 2.1.352 → 2.1.360, Codex 0.178.0 → 0.179.0");
    // A press opens the Agents page.
    app.click("foot-updates updates");
    see(&mut app, "\nagents page ");
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    // Codex updated from there: while its Terminal runs, one is left. It
    // asks first, so that the bar is read while it runs; one that goes at
    // once is followed to its end all the same (the test after this one).
    std::fs::write(host.0.join("update-asks"), "").unwrap();
    let id = opened(&mut app, &host, "button agents-update local.codex", "Update Codex");
    shows(&host, &id, "Update now? [y/N]");
    bar_says(&mut app, Some((1, "Claude Code 2.1.352 → 2.1.360")));
    host.ok(&["write", &id, "y\r"]);
    shows(&host, &id, "Press Return to close.");
    std::fs::remove_file(host.0.join("update-asks")).unwrap();
    // Once it ended, the bar follows what it brought by itself, and never
    // counts it again meanwhile.
    host.ok(&["write", &id, "\r"]);
    assert!(host.run(&["wait", &id]).status.success());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while std::time::Instant::now() < deadline {
        assert_eq!(bar_updates(&mut app).map(|(count, _)| count), Some(1), "{}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The other's update fails: none is left while it runs, and once it
    // ended, the bar counts it again as it is still behind, by itself,
    // though its Terminal still waits for Return. It asks first, so that
    // it runs for as long as the bar is looked at: one that fails at once
    // is over at once.
    std::fs::write(host.0.join("update-fails"), "").unwrap();
    std::fs::write(host.0.join("update-asks"), "").unwrap();
    app.click("foot-updates updates");
    see(&mut app, "\nagents page ");
    let id = opened(&mut app, &host, "button agents-update local.claude", "Update Claude Code");
    shows(&host, &id, "Update now? [y/N]");
    bar_says(&mut app, None);
    host.ok(&["write", &id, "y\r"]);
    shows(&host, &id, "Press Return to close.");
    bar_says(&mut app, Some((1, "Claude Code 2.1.352 → 2.1.360")));
    host.ok(&["write", &id, "\r"]);
    host.run(&["wait", &id]);
    bar_says(&mut app, Some((1, "Claude Code 2.1.352 → 2.1.360")));
    // Once more, as it goes: none is left, and the bar says nothing. It
    // asks first here too, so that the bar is read while it runs.
    std::fs::remove_file(host.0.join("update-fails")).unwrap();
    app.click("foot-updates updates");
    see(&mut app, "\nagents page ");
    let id = opened(&mut app, &host, "button agents-update local.claude", "Update Claude Code");
    shows(&host, &id, "Update now? [y/N]");
    bar_says(&mut app, None);
    host.ok(&["write", &id, "y\r"]);
    shows(&host, &id, "Press Return to close.");
    host.ok(&["write", &id, "\r"]);
    assert!(host.run(&["wait", &id]).status.success());
    std::fs::remove_file(host.0.join("update-asks")).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(2));
    bar_says(&mut app, None);
    assert_eq!(updates(&host.0).len(), 3);
    answered(&host);
}

#[test]
fn the_bar_asks_nothing_while_the_window_is_not_key_and_counts_nothing_with_agent_updates_off() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    // Not the key window: nothing is asked, and nothing said.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(bar_updates(&mut app).is_none() && asked_versions(&host.0) == 0, "{}", app.scene());
    assert!(!host.0.join("r/versions").exists() || std::fs::read_dir(host.0.join("r/versions")).unwrap().next().is_none());
    // The key window: asked as kept, and said.
    app.ask("focus in");
    bar_says(&mut app, Some((1, "Codex 0.178.0 → 0.179.0")));
    // Off in the settings: gone at once.
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "agent-updates = off\n").unwrap();
    bar_says(&mut app, None);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(bar_updates(&mut app).is_none(), "{}", app.scene());
    // On again: asked again, and back.
    std::fs::write(host.0.join("config/settings"), "agent-updates = check\n").unwrap();
    bar_says(&mut app, Some((1, "Codex 0.178.0 → 0.179.0")));
    // The window put away: no more is asked.
    app.ask("focus out");
    std::thread::sleep(std::time::Duration::from_millis(300));
    let asked = asked_versions(&host.0);
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!(asked_versions(&host.0), asked);
    answered(&host);
}

#[test]
fn another_computer_in_front_counts_its_own_updates_and_one_of_before_none() {
    for version in [None, Some("0.25")] {
        let pair = version.map_or_else(Pair::new, Pair::earlier);
        codex(&pair.there.0, "0.178.0", "0.179.0");
        terminal_in(&pair.there, "Orbit", "Shell");
        terminal_in(&pair.here, "Orbit", "Shell");
        let mut app = App::launch(guarded(&mut pair.here.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
        app.ask("resize 1280 800");
        app.ask("focus in");
        until(|| app.row("studio.Orbit").is_some());
        // This computer has no agent behind.
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(bar_updates(&mut app).is_none(), "{}", app.scene());
        app.click("workspace studio.Orbit");
        see(&mut app, "active-computer studio ");
        if version.is_some() {
            // It tells no versions, and is asked none.
            std::thread::sleep(std::time::Duration::from_millis(1500));
            assert!(bar_updates(&mut app).is_none(), "{}", app.scene());
            assert!(!pair.here.0.join("asked-of-earlier").exists(), "{:?}", std::fs::read_to_string(pair.here.0.join("asked-of-earlier")));
            continue;
        }
        bar_says(&mut app, Some((1, "Codex 0.178.0 → 0.179.0")));
        app.click("foot-updates updates");
        see(&mut app, "\nagents page ");
        row_ends(&mut app, "studio.codex", "0.178.0 → 0.179.0");
        send_key(&mut app, ESCAPE, 0);
        until(|| !app.scene().contains("\nagents page "));
        // This computer in front again: its own, which is none.
        app.click("workspace local.Orbit");
        see(&mut app, "active-computer local ");
        bar_says(&mut app, None);
        answered(&pair.there);
    }
}

#[test]
fn an_update_that_ends_at_once_is_followed_by_its_terminal_to_its_end_and_the_bar_and_the_page_count_what_it_brought() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    app.ask("focus in");
    bar_says(&mut app, Some((2, "Claude Code 2.1.352 → 2.1.360, Codex 0.178.0 → 0.179.0")));
    app.click("foot-updates updates");
    see(&mut app, "\nagents page ");
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    // It asks nothing and goes at once: over before a list has it run.
    let id = opened(&mut app, &host, "button agents-update local.codex", "Update Codex");
    shows(&host, &id, "Press Return to close.");
    bar_says(&mut app, Some((1, "Claude Code 2.1.352 → 2.1.360")));
    // The page says so too, its Terminal still waiting for Return.
    app.click("foot-updates updates");
    see(&mut app, "\nagents page ");
    row_ends(&mut app, "local.codex", "0.179.0");
    see(&mut app, "\nbutton agents-update-all local ");
    assert!(line(&mut app, "button agents-update-all local ").ends_with(" | Update 1 Agent"), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    host.ok(&["write", &id, "\r"]);
    host.run(&["wait", &id]);
    assert_eq!(updates(&host.0).len(), 1);
    answered(&host);
}
