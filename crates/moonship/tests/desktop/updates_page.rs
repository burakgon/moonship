//! Updates in Settings (ADR 0078): Moonship and the agents of every computer
//! on one page, brought up to date there, and the switch that has a computer
//! do it by itself.
use super::agents_updates::{hold_updates, let_them_go};
use super::versions::{claude, codex, guarded, line, updates};
use super::*;

/// A window here that shows a Terminal of each computer, on the page.
fn on_the_page(pair: &Pair) -> App {
    terminal_in(&pair.there, "Orbit", "Shell");
    terminal_in(&pair.here, "Orbit", "Shell");
    let mut app = App::launch(guarded(&mut pair.here.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some());
    app.ask("settings updates");
    see(&mut app, "\nupdates page ");
    app
}

/// What a row of the page says, once it says so.
#[track_caller]
fn says(app: &mut App, row: &str, wanted: &str) {
    let deadline = patience();
    loop {
        let said = line(app, &format!("updates-row {row} "));
        if said.split_once(" | ").is_some_and(|(_, said)| said == wanted) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "{row} never says {wanted:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Two computers whose Cores look for new versions by themselves, though not
/// while a test runs, and only tell of them, as their settings have it.
fn that_only_tell() -> Pair {
    let [here, there] = [(), ()].map(|()| {
        let host = Client::new();
        std::fs::write(host.0.join("looks-after"), "600000").unwrap();
        std::fs::create_dir_all(host.0.join("config")).unwrap();
        std::fs::write(host.0.join("config/settings"), "updates = check\nagent-updates = check\n").unwrap();
        codex(&host.0, "0.178.0", "0.179.0");
        host
    });
    claude(&there.0, "2.1.352", "2.1.360");
    for host in [&here, &there] {
        assert!(guarded(&mut host.command(&["open", "--", "cat"])).current_dir(&host.0).status().unwrap().success());
    }
    Pair::reaches(&here, &there, "", "");
    here.ok(&["bridge", "add", "studio", "dev@studio"]);
    let pair = Pair { here, there };
    pair.run(&["bridge", "connect", "studio"]);
    pair
}

#[test]
fn every_computer_is_brought_up_to_date_on_one_page_and_by_itself_where_its_switch_is_on() {
    let pair = that_only_tell();
    hold_updates(&pair.there);
    let mut app = on_the_page(&pair);
    for computer in ["local", "studio"] {
        says(&mut app, &format!("{computer}.codex"), "0.178.0 → 0.179.0 | A newer version is out");
        assert!(line(&mut app, &format!("button updates-itself {computer} ")).ends_with(" | off"), "{}", app.scene());
    }
    says(&mut app, "studio.claude", "2.1.352 → 2.1.360 | A newer version is out");
    // Pressed, it is brought there and the page says how it goes: no tab
    // comes for it.
    let tabs = pair.here.ok(&["layout"]);
    app.click("button updates-update local.codex");
    until(|| line(&mut app, "updates-row local.codex ").contains(" | 0.179.0 | Updated, "));
    assert_eq!(pair.here.ok(&["layout"]), tabs);
    // From now on by itself, on the computer whose switch that is, and what
    // is behind there at once.
    app.click("button updates-itself studio");
    until(|| line(&mut app, "button updates-itself studio ").ends_with(" | on"));
    until(|| app.scene().lines().any(|line| line.starts_with("updates-row studio.") && line.contains(" | Updating to ")));
    until(|| std::fs::read_to_string(pair.there.0.join("config/settings")).unwrap() == "updates = download\nagent-updates = install\n");
    // Nothing of it is the person's to see to.
    assert!(line(&mut app, "foot-updates ").is_empty(), "{}", app.scene());
    let_them_go(&pair.there);
    for (agent, version) in [("codex", "0.179.0"), ("claude", "2.1.360")] {
        until(|| line(&mut app, &format!("updates-row studio.{agent} ")).contains(&format!(" | {version} | Updated by itself, ")));
    }
    assert_eq!((updates(&pair.here.0).len(), updates(&pair.there.0).len()), (1, 2));
    assert_eq!(std::fs::read_to_string(pair.here.0.join("config/settings")).unwrap(), "updates = check\nagent-updates = check\n");
}
