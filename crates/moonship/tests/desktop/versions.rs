//! The Agents card tells which version of its agent each profile runs and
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

/// Opens the Agents card from the start card's foot.
#[track_caller]
fn open_card(app: &mut App) {
    until(|| !app.new_tab().is_empty());
    app.click("button new-tab-agents");
    see(app, "\nagents card ");
}

/// The line of the window's scene that begins so.
fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

/// Waits until the row of `profile` (`local.codex`) ends so.
#[track_caller]
fn row_ends(app: &mut App, profile: &str, end: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while !line(app, &format!("agents-row {profile} ")).ends_with(end) {
        assert!(std::time::Instant::now() < deadline, "{profile} never ends with {end:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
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

/// The new tab that pressing `button` opened, once the card went and the
/// tab is in front with `name`.
#[track_caller]
fn opened(app: &mut App, host: &Client, button: &str, name: &str) -> String {
    let before = tabs(host);
    app.click(button);
    until(|| tabs(host).len() == before.len() + 1);
    let id = tabs(host).into_iter().find(|id| !before.contains(id)).unwrap();
    until(|| !app.scene().contains("\nagents card ") && app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(&format!(" front {name}"))));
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
    open_card(&mut app);
    row_ends(&mut app, "local.codex", " | Codex |  | 0.178.0 → 0.179.0");
    assert!(line(&mut app, "agents-version local.codex ").ends_with(" | 0.178.0 → 0.179.0"), "{}", app.scene());
    // Pressed, it does what Open to Sign In does: the card goes, and the
    // Terminal that updates it opens in front, named for it.
    let id = opened(&mut app, &host, "button agents-update local.codex", "Update Codex");
    shows(&host, &id, "Press Return to close.");
    assert!(screen(&host, &id).contains("Codex is now 0.179.0."), "{}", screen(&host, &id));
    // While it runs, the card says so in the button's place.
    open_card(&mut app);
    row_ends(&mut app, "local.codex", " | Codex |  | 0.179.0 · Updating…");
    see(&mut app, "\nagents-updating local.codex ");
    assert!(!app.scene().contains("\nbutton agents-update local.codex "), "{}", app.scene());
    // Once it ends, the card that stayed open tells what it brought.
    host.ok(&["write", &id, "\r"]);
    row_ends(&mut app, "local.codex", " | Codex |  | 0.179.0");
    assert!(!app.scene().contains("agents-updating local.codex") && !app.scene().contains("button agents-update local.codex"), "{}", app.scene());
    // And so does the card opened again.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents card "));
    open_card(&mut app);
    row_ends(&mut app, "local.codex", " | Codex |  | 0.179.0");
    assert_eq!(updates(&host.0), [format!("codex update codex={}/.codex note=none", host.0.display())]);
    answered(&host);
}

#[test]
fn a_command_that_is_the_persons_is_copied_as_it_is_told() {
    let host = Client::new();
    pi(&host.0);
    let mut app = window(&host);
    open_card(&mut app);
    row_ends(&mut app, "local.pi", " | Pi |  | 1.9.0 → 1.10.0");
    see(&mut app, "\nbutton agents-copy local.pi ");
    assert!(!app.scene().contains("button agents-update local.pi"), "{}", app.scene());
    let told = host.ok(&["agents", "versions", "--json", "pi"]);
    let command = told.split("\"command\":\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_owned();
    assert!(command.starts_with("npm install -g --prefix "), "{told}");
    app.click("button agents-copy local.pi");
    assert!(line(&mut app, "button agents-copy local.pi ").ends_with(" copied"), "{}", app.scene());
    assert_eq!(app.ask("pasteboard").trim(), format!("ok {command}"));
    // A moment later it reads as it did, and nothing was run.
    until(|| !line(&mut app, "button agents-copy local.pi ").ends_with(" copied"));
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
    open_card(&mut app);
    row_ends(&mut app, "local.claude", " | 2.1.352 → 2.1.360");
    row_ends(&mut app, "local.claude@work", " | 2.1.352 → 2.1.360");
    row_ends(&mut app, "local.codex", " | 0.178.0 → 0.179.0");
    let id = opened(&mut app, &host, "button agents-update-all local", "Update Claude Code and Codex");
    shows(&host, &id, "Press Return to close.");
    let shown = screen(&host, &id);
    assert!(shown.contains("Claude Code is now 2.1.360.") && shown.contains("Codex is now 0.179.0."), "{shown}");
    assert_eq!(updates(&host.0), ["claude update codex=none note=none".to_owned(), format!("codex update codex={}/.codex note=none", host.0.display())]);
    host.ok(&["write", &id, "\r"]);
    assert!(host.run(&["wait", &id]).status.success());
    open_card(&mut app);
    row_ends(&mut app, "local.claude", " | 2.1.360");
    row_ends(&mut app, "local.claude@work", " | 2.1.360");
    row_ends(&mut app, "local.codex", " | 0.179.0");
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
    open_card(&mut app);
    row_ends(&mut app, "local.codex", " | 0.178.0 → 0.179.0");
    app.click("button agents-update local.codex");
    see(&mut app, "\nupdate card ");
    assert!(line(&mut app, "update card ").ends_with(" Update Codex now?"), "{}", app.scene());
    let place = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    see(&mut app, &format!("\nupdate-says Busy 2 Codex agents are at work on {place}.\n"));
    // Cancel starts nothing, and the card stays.
    app.click("update cancel");
    until(|| !app.scene().contains("\nupdate card "));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(tabs(&host), before);
    see(&mut app, "\nagents card ");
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

#[test]
fn another_computer_tells_its_versions_and_updates_there_and_an_earlier_one_is_asked_none() {
    let pair = Pair::new();
    codex(&pair.there.0, "0.178.0", "0.179.0");
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::launch(guarded(&mut pair.here.command(&["--on", "studio", "app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    open_card(&mut app);
    row_ends(&mut app, "studio.codex", " | Codex |  | 0.178.0 → 0.179.0");
    // Its Terminal opens there, in front.
    let before = tabs(&pair.there);
    app.click("button agents-update studio.codex");
    until(|| tabs(&pair.there).len() == before.len() + 1);
    let id = tabs(&pair.there).into_iter().find(|id| !before.contains(id)).unwrap();
    until(|| !app.scene().contains("\nagents card ") && app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Update Codex")));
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
    open_card(&mut app);
    row_ends(&mut app, "studio.codex", " | Codex | ");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(line(&mut app, "agents-row studio.codex ").ends_with(" | Codex | ") && !app.scene().contains("agents-version studio."), "{}", app.scene());
    assert!(!pair.here.0.join("asked-of-earlier").exists(), "{:?}", std::fs::read_to_string(pair.here.0.join("asked-of-earlier")));
}

#[test]
fn with_agent_updates_off_a_row_tells_its_version_alone_and_no_address_is_asked() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "agent-updates = off\n").unwrap();
    let mut app = window(&host);
    open_card(&mut app);
    row_ends(&mut app, "local.codex", " | Codex |  | 0.178.0");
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

/// Whether the parts of the row of `profile` lie apart from each other and
/// within the card.
#[track_caller]
fn apart(scene: &str, profile: &str) {
    let card = place(scene, "agents card ").unwrap();
    let parts: Vec<(&str, [i32; 4])> = ["agents-title", "agents-plan", "agents-version", "agents-updating", "button agents-sign-in", "button agents-update", "button agents-copy", "button agents-more"]
        .into_iter()
        .filter_map(|kind| Some((kind, place(scene, &format!("{kind} {profile} "))?)))
        .filter(|(_, r)| r[2] > 0)
        .collect();
    assert!(parts.len() >= 5, "{scene}");
    for (at, (kind, r)) in parts.iter().enumerate() {
        assert!(r[0] >= card[0] && r[1] >= card[1] && r[0] + r[2] <= card[0] + card[2] && r[1] + r[3] <= card[1] + card[3], "{kind} out of the card: {scene}");
        for (other, o) in &parts[at + 1..] {
            let clear = r[0] + r[2] <= o[0] || o[0] + o[2] <= r[0] || r[1] + r[3] <= o[1] || o[1] + o[3] <= r[1];
            assert!(clear, "{kind} {r:?} and {other} {o:?} overlap: {scene}");
        }
    }
}

#[test]
fn the_plans_words_give_way_to_the_version_and_nothing_overlaps_in_the_narrowest_card() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    let mut app = window(&host);
    open_card(&mut app);
    row_ends(&mut app, "local.claude", " | 2.1.352 → 2.1.360");
    until(|| line(&mut app, "agents-row local.claude ").contains(" | Claude Code | Max · Week 24% left · "));
    apart(&app.scene(), "local.claude");
    for size in ["480 700", "320 700"] {
        app.ask(&format!("resize {size}"));
        until(|| line(&mut app, "agents-plan local.claude ").ends_with('…'));
        let scene = app.scene();
        apart(&scene, "local.claude");
        // The version and its button, whole.
        assert!(line(&mut app, "agents-version local.claude ").ends_with(" | 2.1.352 → 2.1.360"), "{scene}");
        see(&mut app, "\nbutton agents-update local.claude ");
    }
    answered(&host);
}
