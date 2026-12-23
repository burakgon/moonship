//! The usage card over the bar (0.31): the accounts of a computer chosen in
//! its head, what each has left and what its agent tells beyond that, extra
//! usage, credits and banked resets, from stand-ins that answer in the
//! shapes AI Usage's recorded answers have. No real agent is run.
use super::*;
use std::path::Path;

/// The stand-ins of the lab: Claude Code by the folder of its profile,
/// Codex with credits and three banked resets, Antigravity, and Pi that
/// tells no limits. What `usage-variant` in the home names changes them.
fn lab_in(host: &Client, profiles: &str) {
    install_in(host, ".local/bin/claude", include_str!("../usage/lab-claude.py"));
    install_in(host, ".local/bin/codex", include_str!("../usage/lab-codex.py"));
    install_in(host, ".local/bin/agy", include_str!("../usage/lab-agy.py"));
    install_in(host, ".local/bin/pi", "#!/bin/sh\ncase \"$1\" in --version) echo 0.50.0;; *) exec cat;; esac\n");
    for folder in ["claude-second", "claude-third", "config"] {
        std::fs::create_dir_all(host.0.join(folder)).unwrap();
    }
    std::fs::write(host.0.join("config/profiles"), profiles).unwrap();
    std::fs::write(host.0.join("usage-variant"), "").unwrap();
}

const PROFILES: &str = "[claude]\n\n[claude@second]\nname = second\nhome = ~/claude-second\n\n[claude@third]\nname = third\nhome = ~/claude-third\n";

/// Lab settings: no sound and no ring of any kind.
const QUIET: &str = "theme = oled\nsounds = off\nring-done = off\nring-asks = off\nring-failed = off\nring-checks = off\nring-tasks = off\nring-limit = off\nring-renewed = off\nring-resets = off\nupdates = off\n";

/// A window on this computer, the key window, at `size`, with the session
/// of `third` in front in Orbit.
fn window(host: &Client, size: (u32, u32)) -> App {
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    // The Core's watch of limits looks soon, for the alerts' pictures.
    let out = host.command(&["open", "--", "claude@third"]).env("MOONSHIP_USAGE_WATCH", "soon").current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.join(".local/bin").display())));
    app.ask(&format!("resize {} {}", size.0, size.1));
    until(|| app.scene().contains("\npane 1 "));
    app.ask("focus in");
    app
}

/// The lines of the scene that begin so.
fn lines(app: &mut App, start: &str) -> Vec<String> {
    app.scene().lines().filter(|line| line.starts_with(start)).map(str::to_owned).collect()
}

/// Waits for a line that begins so and has `has` in it.
#[track_caller]
fn holds(app: &mut App, start: &str, has: &str) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !lines(app, start).iter().any(|line| line.contains(has)) {
        assert!(std::time::Instant::now() < deadline, "{start}… never holds {has:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Opens the card from the bar's account, and asks every account anew.
#[track_caller]
fn open_card(app: &mut App) {
    holds(app, "foot-account ", "local.");
    let account = lines(app, "foot-account ")[0].split(' ').nth(1).unwrap().to_owned();
    app.click(&format!("foot-account {account}"));
    see(app, "\nusage popover ");
    app.click("button usage-refresh");
}

/// Another computer's accounts are asked of its own Core over the bridge,
/// with what its agents tell beyond their limits: Codex's credits and
/// banked resets there.
#[test]
fn the_card_shows_another_computers_accounts_as_its_core_reads_them() {
    let pair = Pair::new();
    lab_in(&pair.here, PROFILES);
    lab_in(&pair.there, "[claude]\n");
    std::fs::write(pair.here.0.join("config/settings"), QUIET).unwrap();
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, (1280, 900));
    until(|| app.row("studio.Ingest").is_some());
    open_card(&mut app);
    // A right click presses nothing on it.
    app.right_click("button usage-picker");
    app.still();
    assert!(!app.scene().contains("\nusage-place "), "{}", app.scene());
    holds(&mut app, "usage-line local.codex ", "credits | Credits | $32.80 | 820 credits");
    holds(&mut app, "usage-line local.claude ", "extra | Extra usage | $31.60 left | of $50.00");
    holds(&mut app, "usage-out local.pi ", "tells no limits");
    app.click("button usage-picker");
    holds(&mut app, "usage-place place1 ", "| studio | 4 accounts");
    app.click("usage-place place1");
    holds(&mut app, "usage popover ", "| studio");
    // The time to go ticks while the test waits (2d 5h becomes 2d 4h):
    // the words before it are what is read.
    holds(&mut app, "usage-line studio.codex ", "resets | Resets | 3 banked | next ends in 2d ");
    holds(&mut app, "usage-block studio.claude ", "| Max");
    // Used chosen: the card and the bar say what is used, and it is kept.
    app.click("button usage-picker");
    app.click("usage-place place0");
    holds(&mut app, "usage popover ", "| This ");
    app.click("button usage-shows-used");
    holds(&mut app, "usage-window local.claude@third ", "| 30% used");
    holds(&mut app, "foot-limit local.claude@third.0 ", " 30%");
    until(|| std::fs::read_to_string(pair.here.0.join("config/settings")).unwrap_or_default().contains("usage-shows = used"));
}

/// Close Tab with the card open closes it alone, and no tab behind it.
#[test]
fn close_tab_closes_the_card_and_no_tab_behind_it() {
    let host = Client::new();
    lab_in(&host, PROFILES);
    std::fs::write(host.0.join("config/settings"), QUIET).unwrap();
    let mut app = window(&host, (1280, 900));
    open_card(&mut app);
    app.ask("command 7");
    until(|| !app.scene().contains("\nusage popover "));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    assert!(scene.contains("\npane 1 ") && !scene.contains("close card ") && host.ok(&["layout"]).contains("tab 1"), "{scene}");
}

/// Left or Used is one choice of the person's: made on the card, the
/// Agents page says its limits so too, and made in the page's row, the bar
/// and the card do.
#[test]
fn what_a_limit_is_said_by_is_chosen_on_the_card_or_the_agents_page_and_holds_everywhere() {
    let pair = Pair::new();
    lab_in(&pair.here, PROFILES);
    std::fs::write(pair.here.0.join("config/settings"), QUIET).unwrap();
    let mut app = window(&pair.here, (1280, 900));
    open_card(&mut app);
    holds(&mut app, "usage-window local.claude@third ", "% left");
    app.click("button usage-shows-used");
    holds(&mut app, "usage-window local.claude@third ", "% used");
    app.click("button usage-agents");
    holds(&mut app, "agents-window local.claude ", "% used");
    holds(&mut app, "agents-account local.claude@third ", "% used");
    holds(&mut app, "button agents-shows-used local.claude ", " chosen | Used");
    app.click("button agents-shows-left local.claude");
    holds(&mut app, "button agents-shows-left local.claude ", " chosen | Left");
    holds(&mut app, "agents-window local.claude ", "% left");
    holds(&mut app, "agents-account local.claude@third ", "% left");
    until(|| std::fs::read_to_string(pair.here.0.join("config/settings")).unwrap_or_default().contains("usage-shows = left"));
    app.ask("key down 35 0 1b 1b 1b");
    open_card(&mut app);
    holds(&mut app, "usage-window local.claude@third ", "% left");
}

/// Saves a frame and what the seam said of it, as `name`.
fn picture(app: &mut App, dir: &Path, name: &str) {
    std::thread::sleep(std::time::Duration::from_millis(400));
    let frame = dir.join(format!("{name}.png"));
    app.ask(&format!("frame {}", frame.display()));
    std::fs::write(dir.join(format!("{name}.txt")), app.scene()).unwrap();
}

/// The card's pictures, in the owner's size, into the folder that
/// `USAGE_PICTURES` names: none in a suite.
#[test]
#[ignore]
fn pictures_of_the_usage_card() {
    let dir = std::path::PathBuf::from(std::env::var("USAGE_PICTURES").expect("USAGE_PICTURES"));
    std::fs::create_dir_all(&dir).unwrap();
    let pair = Pair::new();
    lab_in(&pair.here, PROFILES);
    lab_in(&pair.there, "[claude]\n");
    // On studio, Antigravity has never been read: it could not be.
    std::fs::write(pair.there.0.join("usage-variant"), "codex agyfail").unwrap();
    std::fs::write(pair.here.0.join("config/settings"), QUIET).unwrap();
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, (1736, 1100));
    until(|| app.row("studio.Ingest").is_some());
    open_card(&mut app);
    holds(&mut app, "usage-out local.pi ", "tells no limits");
    holds(&mut app, "usage-block local.claude@third ", "pressed");
    app.ask("mouse move 0 1700 300");
    picture(&mut app, &dir, "u-10-card-third-in-front");
    app.click("button usage-picker");
    holds(&mut app, "usage-place place1 ", "studio");
    picture(&mut app, &dir, "u-11-card-computers-menu");
    app.click("usage-place place1");
    holds(&mut app, "usage-line studio.codex ", "Credits");
    holds(&mut app, "usage-out studio.agy ", "Couldn't check");
    app.ask("mouse move 0 1700 300");
    picture(&mut app, &dir, "u-12-card-on-another-computer");
    app.click("button usage-picker");
    app.click("usage-place place0");
    // Every extra row: third's five hours run out early, a banked reset in
    // its last day.
    std::fs::write(pair.here.0.join("usage-variant"), "low lastday").unwrap();
    app.click("button usage-refresh");
    holds(&mut app, "usage-line local.claude@third ", "runs-out");
    holds(&mut app, "usage-line local.codex ", "resets red");
    app.ask("mouse move 0 1700 300");
    picture(&mut app, &dir, "u-13-card-every-extra-row");
    // The bar where Codex is in front: its red mark.
    send_key(&mut app, 0x35, 0);
    let out = pair.here.command(&["open", "--tab", "--", "codex"]).current_dir(pair.here.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    pair.here.ok(&["focus", String::from_utf8(out.stdout).unwrap().trim()]);
    holds(&mut app, "foot-reset-ends ", "red");
    app.ask("mouse move 0 1700 300");
    picture(&mut app, &dir, "u-14-bar-banked-reset-last-day");
    let r: Vec<i32> = lines(&mut app, "foot-reset-ends ")[0].split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("mouse move 0 {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2));
    std::thread::sleep(std::time::Duration::from_millis(1200));
    picture(&mut app, &dir, "u-15-bar-banked-reset-tooltip");
    // Accounts that cannot be read now: the last reading stands, dimmed.
    std::fs::write(pair.here.0.join("usage-variant"), "codexfail agyfail").unwrap();
    open_card(&mut app);
    holds(&mut app, "usage-block local.codex ", "Last reading");
    holds(&mut app, "usage-block local.agy ", "Last reading");
    app.ask("mouse move 0 1700 300");
    picture(&mut app, &dir, "u-16-card-accounts-that-cannot-be-read");
    // Used chosen.
    app.click("button usage-shows-used");
    holds(&mut app, "usage-window local.claude@third ", "used");
    picture(&mut app, &dir, "u-17-card-used-chosen");
    app.click("button usage-shows-left");
    send_key(&mut app, 0x35, 0);
    // A session of studio in front: the bar shows studio's account.
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    holds(&mut app, "foot-account ", "studio.");
    app.ask("mouse move 0 1700 300");
    picture(&mut app, &dir, "u-19-bar-studio-in-front");
}

/// The two alerts the Core tells, in the bell's list, and Settings ›
/// Notifications in its three groups.
#[test]
#[ignore]
fn pictures_of_the_two_alerts() {
    let dir = std::path::PathBuf::from(std::env::var("USAGE_PICTURES").expect("USAGE_PICTURES"));
    std::fs::create_dir_all(&dir).unwrap();
    let pair = Pair::new();
    lab_in(&pair.here, PROFILES);
    std::fs::write(pair.here.0.join("config/settings"), QUIET).unwrap();
    // What the Core saw before: second's week run out, to reset a minute
    // ago; now second's week reads anew, and a banked reset of Codex is in
    // its last day.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    std::fs::create_dir_all(pair.here.0.join("state")).unwrap();
    std::fs::write(pair.here.0.join("state/usage-alerts"), format!("a\tclaude@second\nw\tclaude@second\tWeek \t{}\t1\n", now - 60)).unwrap();
    std::fs::write(pair.here.0.join("usage-variant"), "secondrenewed lastday").unwrap();
    let mut app = window(&pair.here, (1736, 1100));
    holds(&mut app, "button bell ", "Notifications 2");
    app.click("button bell");
    see(&mut app, "\nbell-row ");
    app.ask("mouse move 0 1700 300");
    picture(&mut app, &dir, "u-20-bell-with-the-two-alerts");
    send_key(&mut app, 0x35, 0);
    // The page as it comes: every kind as by default, but no sound here.
    std::fs::write(pair.here.0.join("config/settings"), "theme = oled\nsounds = off\nupdates = off\n").unwrap();
    app.ask("settings notifications");
    see(&mut app, "\nsetting card ");
    app.ask("mouse move 0 3000 300");
    picture(&mut app, &dir, "u-21-settings-notifications");
}

/// A computer whose Core is of before 0.31 refuses the kinds a window of
/// now names, as 0.30.2 answers words it does not know: its list reads all
/// the same, its count is right and Mark All Read works, asked without
/// them; nothing of it is drawn as a fault.
#[test]
fn the_bell_of_a_computer_of_before_reads_and_marks_read_without_the_kinds() {
    let pair = Pair::earlier("0.30");
    terminal_in(&pair.there, "Ingest", "Shell");
    pair.there.ok(&["list", "notify", "checks", "Checks failed on studio", "", "", "0", "", "pr-1"]);
    pair.there.ok(&["list", "notify", "tasks", "Nightly tests ran", "", "", "0", "", "t-1"]);
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    std::fs::write(pair.here.0.join("config/settings"), QUIET).unwrap();
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    holds(&mut app, "button bell ", "Notifications 2");
    app.click("button bell");
    holds(&mut app, "bell-row ", "Checks failed on studio");
    assert!(!app.scene().contains("\nbell-empty "), "{}", app.scene());
    app.click("button bell-head");
    holds(&mut app, "button bell ", "Notifications 0");
    let told = pair.there.ok(&["list", "notifications", "--json"]);
    assert!(told.contains(r#""unread":0,"#), "{told}");
    // With nothing unread left, a row's menu has nothing to do to them all.
    assert_eq!(app.menu_of("bell-row 0"), ["Mark as Unread"]);
}

/// The card goes along with the bar it stands over as the window changes its
/// size: it stayed where it had been opened, half of it out of a lower
/// window.
#[test]
fn the_card_stays_over_the_bar_as_the_window_changes_its_size() {
    let pair = Pair::new();
    lab_in(&pair.here, PROFILES);
    std::fs::write(pair.here.0.join("config/settings"), QUIET).unwrap();
    let mut app = window(&pair.here, (1280, 900));
    open_card(&mut app);
    for (width, height) in [(1280, 640), (700, 640), (1280, 900)] {
        app.ask(&format!("resize {width} {height}"));
        // Whole in the window, and right over the bar: the room under its
        // foot is as it was.
        until(|| {
            let [x, y, wide, high] = rect_of(&app.scene(), "usage popover ");
            let under = height * 2 - (y + high);
            x >= 0 && y >= 0 && x + wide <= width * 2 && (1..120).contains(&under)
        });
    }
}
