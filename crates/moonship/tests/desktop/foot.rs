//! The bar at the bottom of the window: status alone, in words (0.30): the
//! account of the session in front and each limit of its plan (0.31). Settings and the computer in front stand at the Sidebar's
//! foot over it, the bell in the Sidebar's head. Stand-ins tell it.
use super::*;
use crate::made_up::{agent, claude};

/// Claude Code as the window asks it what its plan has left: `USED` of its
/// week, as the profile's environment says, and a line in `plans-asked`
/// each time it is asked, and `WHO` is signed in there. Asked its version, it
/// says it. Started, it says in `plans-started` with which `USED` and which
/// words.
const PLAN: &str = r#"#!/bin/sh
[ "$1" = --version ] && { echo '2.1.352 (Claude Code)'; exit 0; }
# Run in a Terminal, as a session: an agent at rest, asked nothing.
[ "$1" = -p ] || { echo "$USED $*" >> "$HOME/plans-started"; exec cat; }
echo "${USED-none}" >> "$HOME/plans-asked"
# Two days on, as the date program of a Mac and as that of Linux are asked.
resets=$(/bin/date -u -v+2d '+%Y-%m-%dT06:00:00+00:00' 2>/dev/null || /bin/date -u -d '+2 days' '+%Y-%m-%dT06:00:00+00:00')
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"'"${WHO-someone@example.com}"'","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}}}}' ;;
    *'"get_usage"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":'"$USED"',"resets_at":"'"$resets"'","scope":null,"is_active":true},{"kind":"weekly_scoped","group":"weekly","percent":41,"resets_at":"'"$resets"'","scope":{"model":{"display_name":"Opus"}},"is_active":false}]}}}}' ;;
  esac
done
"#;

/// A profile of Claude Code whose plan has `used` of its week used.
pub(super) fn plan(home: &Client, id: &str, name: &str, used: u32) -> String {
    format!("[claude@{id}]\nname = {name}\nprogram = {}\nenvironment = USED={used}\n\n", home.0.join("plan").display())
}

/// Claude Code and Codex on `home`, these profiles, and a Terminal in
/// Orbit.
pub(super) fn computer(home: &Client, profiles: &str) {
    claude(&home.0);
    agent(&home.0, "codex");
    install_in(home, "plan", PLAN);
    std::fs::create_dir_all(home.0.join("config")).unwrap();
    std::fs::write(home.0.join("config/profiles"), profiles).unwrap();
    terminal_in(home, "Orbit", "Shell");
}

/// Work with most left, Low under a quarter, Out with nothing, and Gone,
/// whose folder is not there: signed out.
fn four(home: &Client) -> String {
    let gone = format!("[claude@gone]\nname = Gone\nhome = ~/.claude-gone\nprogram = {}\n", home.0.join("plan").display());
    plan(home, "work", "Work", 19) + &plan(home, "low", "Low", 88) + &plan(home, "out", "Out", 100) + &gone
}

/// A window of this computer, 1280 by 800, the key window as `key` says.
pub(super) fn window(host: &Client, key: bool) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane "));
    if key {
        app.ask("focus in");
    }
    app
}

/// The account the bar shows, as the seam says it: its name, rect and
/// words.
fn account(app: &mut App) -> Option<(String, [i32; 4], String)> {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("foot-account "))?;
    let words: Vec<&str> = line.splitn(6, ' ').collect();
    let rect = [1, 2, 3, 4].map(|at| words[at].parse().unwrap());
    Some((words[0].to_owned(), rect, words[5].to_owned()))
}

/// Its limits, as the seam says them: their names and words.
fn limits(app: &mut App) -> Vec<(String, [i32; 4], String)> {
    app.scene()
        .lines()
        .filter_map(|line| line.strip_prefix("foot-limit "))
        .map(|line| {
            let words: Vec<&str> = line.splitn(6, ' ').collect();
            let rect = [1, 2, 3, 4].map(|at| words[at].parse().unwrap());
            (words[0].to_owned(), rect, words[5].to_owned())
        })
        .collect()
}

/// A Terminal started through a profile, in front.
pub(super) fn started(host: &Client, profile: &str) {
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let out = host.command(&["open", "--tab", "--", profile]).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", String::from_utf8(out.stdout).unwrap().trim()]);
}

/// How often a plan was asked what it has left.
pub(super) fn asked(home: &Client) -> usize {
    std::fs::read_to_string(home.0.join("plans-asked")).unwrap_or_default().lines().count()
}

/// The tip under the pointer at the middle of `rect`.
fn tip_of(app: &mut App, [x, y, w, h]: [i32; 4]) -> String {
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    app.ask("tip").trim().strip_prefix("ok").unwrap_or_default().trim().replace("\\n", "\n")
}

#[test]
fn with_no_agent_in_front_the_bar_names_the_account_new_work_and_plus_open_on_and_never_the_one_used_last() {
    let host = Client::new();
    computer(&host, &four(&host));
    // Low was started last, in this project too; All Projects' default is
    // Work.
    std::fs::write(host.0.join("config/settings"), "new-work-agent = claude@work\n").unwrap();
    started(&host, "claude@low");
    host.ok(&["focus", "1"]);
    let mut app = window(&host, true);
    until(|| account(&mut app).is_some());
    let bar = |app: &mut App| account(app).map(|(id, _, words)| (id, words));
    let named = |id: &str, words: &str| Some((id.to_owned(), words.to_owned()));
    until(|| app.scene().lines().any(|line| line.starts_with("foot-account ") && line.contains(" new-work ")));
    assert_eq!(bar(&mut app), named("local.claude@work", "new-work Work"), "{}", app.scene());
    app.new_tab();
    assert!(app.picks().iter().any(|row| row.starts_with("*Claude Code · Work ")), "{:?}", app.picks());
    send_key(&mut app, 0x35, 0);
    app.click("button new-workspace");
    see(&mut app, "\nnew-workspace page ");
    assert!(app.scene().lines().any(|line| line.starts_with("chip agent ") && line.contains("Claude Code · Work")), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    // Another in Settings is another here at once; the project's own comes
    // before it; a Terminal only is no account's.
    std::fs::write(host.0.join("config/settings"), "new-work-agent = claude@out\n").unwrap();
    until(|| bar(&mut app) == named("local.claude@out", "new-work Out"));
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    host.ok(&["profiles", "always", orbit.to_str().unwrap(), "profile", "claude@low"]);
    until(|| bar(&mut app) == named("local.claude@low", "new-work Low"));
    host.ok(&["profiles", "always", orbit.to_str().unwrap(), "profile", "none"]);
    std::fs::write(host.0.join("config/settings"), "new-work-agent = terminal\n").unwrap();
    until(|| account(&mut app).is_none());
}

#[test]
fn the_bar_shows_the_account_of_the_session_in_front_and_a_press_opens_the_card_lit_on_it() {
    let host = Client::new();
    computer(&host, &four(&host));
    started(&host, "claude@low");
    let mut app = window(&host, true);
    until(|| account(&mut app).is_some_and(|(id, ..)| id == "local.claude@low") && limits(&mut app).len() == 2);
    // Each limit of its plan in its plan's order: its name, what is left
    // and the time until it resets.
    let said: Vec<String> = limits(&mut app).into_iter().map(|(_, _, words)| words).collect();
    assert!(said[0].starts_with("plain Week 12% ") && said[1].starts_with("plain Opus week 59% "), "{said:?}");
    let scene = app.scene();
    // One line along the bottom, 30 points high, the account at its start.
    let foot = rect_of(&scene, "foot bar ");
    assert_eq!(foot, [0, 1600 - 60, 2560, 60]);
    let (_, at, words) = account(&mut app).unwrap();
    assert!(at[0] < 40 && words == "Low", "{scene}");
    // Nothing of the Sidebar stands on it: Settings and the computer in
    // front over it, the bell in the list's head (0.30).
    let (computers, settings, bell) = (rect_of(&scene, "button computers "), rect_of(&scene, "button settings "), rect_of(&scene, "button bell "));
    assert!(settings[1] + settings[3] <= foot[1] && computers[1] + computers[3] <= foot[1] && bell[1] < 100, "{scene}");
    // The work's card ends above the bar as far from it as it was from
    // the window's edge.
    let card = rect_of(&scene, "card window ");
    assert_eq!(card[1] + card[3], foot[1] - 12, "{scene}");
    // Under the pointer: the account, its plan, each limit whole.
    let tip = tip_of(&mut app, at);
    assert!(tip.starts_with("Claude Code · Low · Max\nsomeone@example.com\nWeek 12% left · resets ") && tip.ends_with("\nPress for every account"), "{tip}");
    // A press opens the card, the account in front lit; another session in
    // front, the bar follows it at once.
    app.click("foot-account local.claude@low");
    see(&mut app, "\nusage popover ");
    until(|| app.scene().lines().any(|line| line.starts_with("usage-block local.claude@low ") && line.contains(" pressed")));
    send_key(&mut app, 0x35, 0);
    started(&host, "claude@out");
    until(|| account(&mut app).is_some_and(|(id, ..)| id == "local.claude@out"));
    // Used up: the limit that holds it back alone, and who can work.
    until(|| limits(&mut app).first().is_some_and(|(_, _, words)| words.starts_with("plain Week used up")));
    assert!(app.scene().contains("\nfoot-can-work local.claude@work "), "{}", app.scene());
}

#[test]
fn an_account_without_a_name_says_who_is_signed_in_wherever_it_has_to_be_told_from_another() {
    let host = Client::new();
    // Claude Code as it is installed, signed in as somebody, beside Work.
    let own = format!("[claude]\nprogram = {}\nenvironment = USED=30 WHO=kim@example.com\n\n", host.0.join("plan").display());
    computer(&host, &(own + &plan(&host, "work", "Work", 19)));
    started(&host, "claude");
    let mut app = window(&host, true);
    until(|| account(&mut app).is_some_and(|(id, _, words)| id == "local.claude" && words == "kim@example.com") && limits(&mut app).len() == 2);
    // Under the pointer at its tab.
    let front = app.scene().lines().find_map(|line| line.strip_prefix("tab ").filter(|tab| tab.contains(" front"))).map(|tab| tab.split(' ').next().unwrap().to_owned()).unwrap();
    let tab = rect_of(&app.scene(), &format!("tab {front} "));
    let tip = tip_of(&mut app, tab);
    assert!(tip.contains(" · kim@example.com"), "{tip}");
    // Among the accounts that "+" offers, and those whose plans are read.
    until(|| app.new_tab().iter().any(|row| row.starts_with("Claude Code") && !row.contains("Work")));
    assert!(app.scene().lines().any(|line| line.starts_with("picker-whose ") && line.ends_with(" kim@example.com")), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    // One with a name goes by that, and says under the pointer whose it is.
    started(&host, "claude@work");
    until(|| account(&mut app).is_some_and(|(id, _, words)| id == "local.claude@work" && words == "Work"));
    let (_, at, _) = account(&mut app).unwrap();
    assert!(tip_of(&mut app, at).starts_with("Claude Code · Work · Max\nsomeone@example.com\n"));
}

#[test]
fn only_the_key_window_asks_and_not_again_before_what_it_has_is_five_minutes_old() {
    let host = Client::new();
    computer(&host, &plan(&host, "work", "Work", 19));
    started(&host, "claude@work");
    let mut app = window(&host, false);
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(asked(&host), 0);
    assert!(limits(&mut app).is_empty());
    app.ask("focus in");
    until(|| !limits(&mut app).is_empty());
    assert_eq!(asked(&host), 1);
    // Away and back: what it has is new enough.
    app.ask("focus out");
    app.ask("focus in");
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(asked(&host), 1);
}

#[test]
fn with_the_bar_off_the_sidebars_foot_is_as_it_was_and_nothing_is_asked() {
    let host = Client::new();
    computer(&host, &four(&host));
    started(&host, "claude@work");
    std::fs::write(host.0.join("config/settings"), "bar = off\n").unwrap();
    let mut app = window(&host, true);
    std::thread::sleep(std::time::Duration::from_millis(800));
    let scene = app.scene();
    assert!(!scene.contains("\nfoot") && asked(&host) == 0, "{scene}");
    // On the Sidebar's own foot, in its line 36 points high at the window's
    // edge, and the cards down to that edge.
    let (computers, settings) = (rect_of(&scene, "button computers "), rect_of(&scene, "button settings "));
    assert_eq!((computers[1] + computers[3] / 2, settings[1] + settings[3] / 2), (1600 - 36, 1600 - 36));
    let card = rect_of(&scene, "card window ");
    assert_eq!(card[1] + card[3], 1600 - 12, "{scene}");
    // The updates of agents turned off and on again: no version is asked
    // for a bar that is not there.
    std::fs::write(host.0.join("config/settings"), "bar = off\nagent-updates = off\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    std::fs::write(host.0.join("config/settings"), "bar = off\nagent-updates = check\n").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert!(!host.0.join("r/versions").exists());
    // Turned on, it is there at once, and asks.
    std::fs::write(host.0.join("config/settings"), "bar = on\n").unwrap();
    until(|| !limits(&mut app).is_empty());
    let settings = rect_of(&app.scene(), "button settings ");
    assert_eq!(settings[1] + settings[3] / 2, 1600 - 60 - 36);
}

#[test]
fn as_the_window_narrows_the_times_go_first_then_the_names_and_the_rings_stay() {
    let host = Client::new();
    computer(&host, &four(&host));
    started(&host, "claude@low");
    let mut app = window(&host, true);
    until(|| limits(&mut app).len() == 2);
    see(&mut app, "\nfoot-room all named");
    // The Sidebar hidden: the bar stays as it was, no navigation on it.
    app.click("button sidebar");
    until(|| !app.scene().contains("\nedge sidebar "));
    let scene = app.scene();
    assert!(!scene.contains("\nbutton settings ") && !scene.contains("\nbutton computers "), "{scene}");
    app.click("button sidebar");
    see(&mut app, "\nedge sidebar ");
    let mut seen = Vec::new();
    for width in [1280, 900, 640, 560, 520, 480, 440, 400, 360, 320, 290, 260] {
        app.ask(&format!("resize {width} 560"));
        std::thread::sleep(std::time::Duration::from_millis(150));
        let scene = app.scene();
        let room = scene.lines().find_map(|line| line.strip_prefix("foot-room ")).unwrap_or_default().to_owned();
        seen.push((width, room, limits(&mut app).len()));
    }
    let rank = |room: &str| ["all named", "no-reset named", "bare named", "bare"].iter().position(|known| *known == room).unwrap_or(9);
    assert!(seen.windows(2).all(|two| rank(&two[0].1) <= rank(&two[1].1)), "{seen:?}");
    // The names go before any ring does.
    assert!(seen.iter().any(|(_, room, _)| room.starts_with("bare")), "{seen:?}");
    assert!(seen.iter().filter(|(_, room, _)| !room.starts_with("bare")).all(|(_, _, limits)| *limits == 2), "{seen:?}");
}

#[test]
fn a_computer_brought_in_front_shows_the_account_of_its_session_in_front() {
    let pair = Pair::new();
    computer(&pair.here, &plan(&pair.here, "work", "Work", 19));
    computer(&pair.there, &plan(&pair.there, "lab", "Lab", 88));
    started(&pair.here, "claude@work");
    started(&pair.there, "claude@lab");
    let mut app = window(&pair.here, true);
    until(|| app.row("studio.Orbit").is_some());
    until(|| account(&mut app).is_some_and(|(id, ..)| id == "local.claude@work"));
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    // The session in front there: its account, read by studio's Core.
    until(|| account(&mut app).is_some_and(|(id, ..)| id == "studio.claude@lab") && !limits(&mut app).is_empty());
    app.back_to("local.Orbit");
    see(&mut app, "active-computer local ");
    until(|| account(&mut app).is_some_and(|(id, ..)| id == "local.claude@work"));
}

/// Another computer in front whose bar has nothing to ask, as one with no
/// profiles: its bar is tended as it comes in front, and not again at
/// every move of the pointer after.
#[test]
fn a_computer_in_front_with_nothing_to_ask_has_its_bar_tended_once_and_not_at_every_event() {
    let pair = Pair::new();
    computer(&pair.here, &plan(&pair.here, "work", "Work", 19));
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = window(&pair.here, true);
    until(|| app.row("studio.Orbit").is_some());
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    let tended = |app: &mut App| app.ask("tended").trim().trim_start_matches("ok").trim().parse::<u64>().unwrap();
    let start = tended(&mut app);
    for _ in 0..50 {
        tended(&mut app);
    }
    let asked = tended(&mut app) - start;
    let start = tended(&mut app);
    for x in 0..50 {
        app.ask(&format!("mouse move 0 {} 300", 400 + x));
    }
    let moved = tended(&mut app) - start;
    assert!(moved <= asked + 5, "tended {moved} times for 50 moves of the pointer, {asked} for 50 lines that moved nothing");
}

#[test]
fn another_computer_in_front_shows_its_own_account_and_one_of_before_none() {
    let pair = Pair::new();
    computer(&pair.there, &plan(&pair.there, "work", "Work", 19));
    started(&pair.there, "claude@work");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("focus in");
    until(|| account(&mut app).is_some_and(|(id, ..)| id == "studio.claude@work") && !limits(&mut app).is_empty());
    assert_eq!(asked(&pair.there), 1);
    drop(app);

    let pair = Pair::earlier("0.24");
    computer(&pair.there, &plan(&pair.there, "work", "Work", 19));
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("focus in");
    std::thread::sleep(std::time::Duration::from_millis(800));
    // Its bar, with no account; it was asked nothing of profiles or plans.
    let scene = app.scene();
    assert!(scene.contains("\nfoot bar ") && !scene.contains("\nfoot-account "), "{scene}");
    assert!(!pair.here.0.join("asked-of-earlier").exists() && asked(&pair.there) == 0);
}

/// An agent that works until it reads a line, and is done then.
const WORKS: &str = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=done\033\\'; exec cat";

/// The cup at the bar's end: where, how it stands (held, allowed or
/// never), and whose (here, or the computer's name).
fn cup(app: &mut App) -> Option<([i32; 4], String, String)> {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("foot-awake awake "))?;
    let mut words = line.rsplit(' ');
    let whose = words.next()?.to_owned();
    let state = words.next()?.to_owned();
    Some((rect_of(line, "foot-awake awake "), state, whose))
}

/// How the cup stands now.
fn cup_state(app: &mut App) -> String {
    cup(app).map(|(_, state, _)| state).unwrap_or_default()
}

fn alive(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().unwrap().success()
}

/// How this computer is called, as the tip says it.
const HERE: &str = if cfg!(target_os = "linux") { "This computer" } else { "This Mac" };

#[test]
fn this_computers_cup_stands_in_three_states_and_its_card_sets_when_it_is_kept_awake() {
    let host = Client::new();
    let held = awake(&host);
    computer(&host, "");
    let mut app = window(&host, true);
    // Always there for this computer: allowed, not needed now.
    until(|| cup_state(&mut app) == "allowed");
    assert!(held().is_empty() && cup(&mut app).unwrap().2 == "here");
    // An agent at work: held, lit, with its words.
    let agent = host.ok(&["open", "--", "sh", "-c", WORKS]).trim().to_owned();
    until(|| cup_state(&mut app) == "held");
    until(|| held().len() == 1);
    let hold = held()[0].clone();
    let (rect, ..) = cup(&mut app).unwrap();
    assert_eq!(tip_of(&mut app, rect), format!("{HERE} is kept awake now"));
    // Its card: the three choices, the one in force chosen, and the
    // screen's switch; Never ends the hold at once and writes the setting.
    app.click("foot-awake awake");
    see(&mut app, "\nawake-card ");
    assert!(app.scene().contains(" agents ") && app.scene().lines().any(|l| l.starts_with("awake-choice agents ") && l.ends_with(" chosen")), "{}", app.scene());
    app.click("awake-choice off");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).unwrap_or_default().contains("awake = off\n"));
    until(|| cup_state(&mut app) == "never" && !alive(&hold));
    // The screen's switch: written as the screen staying on.
    app.click("awake-screen");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).unwrap_or_default().contains("awake-screen = on\n"));
    app.ask("key down 35 0 1b 1b 1b"); // Esc
    until(|| !app.scene().contains("\nawake-card "));
    // Back to While Agents Work, in the file as in Settings: held again
    // while the agent works.
    std::fs::write(host.0.join("config/settings"), "awake = agents\n").unwrap();
    until(|| cup_state(&mut app) == "held" && held().len() == 2);
    let hold = held()[1].clone();
    // The agent stopped: held a while more, then allowed again.
    host.ok(&["write", &agent, "\r"]);
    let stopped = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_millis(1000));
    assert!(cup_state(&mut app) == "held" && alive(&hold), "{}", app.scene());
    until(|| cup_state(&mut app) == "allowed");
    assert!(!alive(&hold) && stopped.elapsed() >= std::time::Duration::from_millis(AWAKE_AFTER), "{:?}", stopped.elapsed());
}

#[test]
fn another_computers_cup_tells_its_own_and_its_card_sets_it_there_and_one_of_before_says_so() {
    for version in [None, Some("0.25")] {
        let (pair, held) = Pair::kept_awake(version);
        computer(&pair.here, "");
        computer(&pair.there, "");
        let mut app = window(&pair.here, true);
        until(|| app.row("studio.Orbit").is_some());
        app.back_to("studio.Orbit");
        see(&mut app, "active-computer studio ");
        let agent = pair.there.ok(&["open", "--", "sh", "-c", WORKS]).trim().to_owned();
        // It holds over there either way.
        until(|| held().len() == 1);
        if version.is_some() {
            // One of before tells no hold: the cup stands as allowed.
            std::thread::sleep(std::time::Duration::from_millis(800));
            assert_eq!(cup_state(&mut app), "allowed", "{}", app.scene());
            continue;
        }
        until(|| cup_state(&mut app) == "held");
        let (rect, _, whose) = cup(&mut app).unwrap();
        assert_eq!(whose, "studio");
        assert_eq!(tip_of(&mut app, rect), "studio is kept awake now");
        // Its card asks that computer, and Never is written there.
        app.click("foot-awake awake");
        until(|| app.scene().lines().any(|l| l.starts_with("awake-choice agents ") && l.ends_with(" chosen")));
        assert!(app.scene().contains(" Keep studio Awake\n"), "{}", app.scene());
        app.click("awake-choice off");
        until(|| std::fs::read_to_string(pair.there.0.join("config/settings")).unwrap_or_default().contains("awake = off\n"));
        assert!(!std::fs::read_to_string(pair.here.0.join("config/settings")).unwrap_or_default().contains("awake = off"));
        until(|| cup_state(&mut app) == "never");
        pair.there.ok(&["write", &agent, "\r"]);
    }
}

/// A development server of Python's, working in no folder of anyone's,
/// that says the port it listens on.
const SERVES: &str = "import os, http.server as h\nos.chdir('/')\ns = h.HTTPServer(('127.0.0.1', 0), h.BaseHTTPRequestHandler)\nprint(s.server_port, flush=True)\ns.serve_forever()\n";

/// A server started outside every Terminal, working in `folder`: its
/// process, ended with it, and its port.
struct Serving(std::process::Child, u16);

impl Serving {
    fn start(program: &std::path::Path, args: &[&str], folder: &std::path::Path) -> Self {
        use std::io::BufRead;
        std::fs::create_dir_all(folder).unwrap();
        let mut child = Command::new(program).args(args).current_dir(folder).env_clear().env("PATH", "/usr/bin:/bin").stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut line = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
        Serving(child, line.trim().parse().unwrap_or_else(|_| panic!("no port: {line:?}")))
    }

    /// Python, working in `folder` itself.
    fn python(folder: &std::path::Path) -> Self {
        Self::start("/usr/bin/python3".as_ref(), &["-I", "-c", &SERVES.replace("os.chdir('/')", "")], folder)
    }

    /// A program called `java`, as the build daemons of Gradle and Kotlin
    /// are, working in `folder`.
    fn java(home: &Client, folder: &std::path::Path) -> Self {
        let java = home.0.join("daemons/java");
        std::fs::create_dir_all(java.parent().unwrap()).unwrap();
        std::fs::copy("/usr/bin/perl", &java).unwrap();
        crate::stand_ins::ready_to_run(&java);
        let listen = r#"use IO::Socket::INET; $| = 1; my $s = IO::Socket::INET->new(LocalAddr => "127.0.0.1", LocalPort => 0, Listen => 5) or die; print $s->sockport, "\n"; sleep 120"#;
        Self::start(&java, &["-e", listen], folder)
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A server in a Terminal of `home`, which works elsewhere: its port.
fn served_in_a_terminal(home: &Client) -> u16 {
    let out = home.command(&["open", "--", "/usr/bin/python3", "-I", "-c", SERVES]).current_dir(home.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    let mut port = None;
    until(|| {
        port = home.ok(&["read", &id]).lines().find_map(|line| line.trim().parse::<u16>().ok());
        port.is_some()
    });
    port.unwrap()
}

/// What the bar's end says of the servers: its rect and words.
fn servers(app: &mut App) -> Option<([i32; 4], String)> {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("foot-servers servers "))?;
    Some((rect_of(line, "foot-servers servers "), line.splitn(7, ' ').nth(6).unwrap().to_owned()))
}

/// The home folder is in the list without a project where a Terminal is open
/// there, and as one where a person added it: a server outside every Terminal
/// counts by a folder below the home folder that is a project's, and the home
/// folder itself makes none the work's, as it would every daemon that works
/// under it.
#[test]
fn a_workspace_at_home_makes_no_server_that_works_under_the_home_folder_the_works() {
    let host = Client::new();
    computer(&host, "");
    terminal_in(&host, "", "Home");
    host.ok(&["projects", "add", host.0.to_str().unwrap()]);
    let in_project = Serving::python(&host.0.join("Orbit/web"));
    let daemon = Serving::java(&host, &host.0.join("daemons"));
    let mut app = window(&host, true);
    until(|| app.row("local.Home").is_some() && app.scene().contains("\ntemp local.Home "));
    until(|| servers(&mut app).is_some());
    let (rect, words) = servers(&mut app).unwrap();
    let tip = tip_of(&mut app, rect);
    assert_eq!((words.as_str(), tip.as_str()), ("1 server", format!("Python on {}", in_project.1).as_str()), "the daemon's on {}", daemon.1);
}

#[test]
fn the_bar_counts_the_servers_of_this_computers_work_looked_for_only_by_the_key_window() {
    let host = Client::new();
    computer(&host, "");
    // One in a Terminal, one outside with its folder in a project, one
    // outside both: a build daemon's, which is no one's work.
    let in_terminal = served_in_a_terminal(&host);
    let in_project = Serving::python(&host.0.join("Orbit/web"));
    let daemon = Serving::java(&host, &host.0.join("daemons"));
    let mut app = window(&host, false);
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert!(servers(&mut app).is_none(), "looked for while not the key window: {}", app.scene());
    app.ask("focus in");
    until(|| servers(&mut app).is_some());
    let (rect, words) = servers(&mut app).unwrap();
    assert_eq!(words, "2 servers");
    // At the bar's end, just before the cup, which stands there always (0.31).
    let (cup_at, ..) = cup(&mut app).unwrap();
    assert!(rect[0] + rect[2] <= cup_at[0] && (rect[1], rect[3]) == (1544, 52), "{rect:?} {cup_at:?}");
    let mut ports = [in_terminal, in_project.1];
    ports.sort_unstable();
    assert_eq!(tip_of(&mut app, rect), format!("Python on {}, Python on {}", ports[0], ports[1]));
    // A press opens them, as the command does: the same two.
    app.click("foot-servers servers");
    see(&mut app, "\nsearch servers ");
    let listed = |app: &mut App| app.picks().into_iter().filter(|row| row.trim_start_matches('*').starts_with("localhost:")).collect::<Vec<_>>();
    until(|| listed(&mut app).len() == 2);
    let picks = listed(&mut app);
    assert!(ports.iter().all(|port| picks.iter().any(|row| row.trim_start_matches('*').starts_with(&format!("localhost:{port} |")))), "{picks:?}");
    assert!(!picks.iter().any(|row| row.contains(&format!(":{} ", daemon.1))), "{picks:?}");
}

#[test]
fn another_computer_in_front_counts_its_own_servers_and_one_of_before_too() {
    for earlier in [false, true] {
        let pair = if earlier { Pair::earlier("0.25") } else { Pair::new() };
        computer(&pair.here, "");
        computer(&pair.there, "");
        let _here = Serving::python(&pair.here.0.join("Orbit"));
        let there = served_in_a_terminal(&pair.there);
        // Here, a server of the other's project folder is no one's work.
        let _stray = Serving::python(&pair.there.0.join("Orbit/stray"));
        let mut app = window(&pair.here, true);
        until(|| servers(&mut app).is_some_and(|(_, words)| words == "1 server"));
        until(|| app.row("studio.Orbit").is_some());
        app.back_to("studio.Orbit");
        see(&mut app, "active-computer studio ");
        // Its own Terminals and folders decide there: the stray one is in
        // its project, the other's is in neither.
        until(|| servers(&mut app).is_some_and(|(_, words)| words == "2 servers"));
        let (rect, _) = servers(&mut app).unwrap();
        assert!(tip_of(&mut app, rect).contains(&format!("Python on {there}")));
    }
}

/// The account and its limits are one button: from the account to the end
/// of its last limit, pressed anywhere along it, it opens the card.
#[test]
fn the_account_and_its_limits_are_one_button_that_opens_the_card() {
    let host = Client::new();
    computer(&host, &four(&host));
    started(&host, "claude@work");
    let mut app = window(&host, true);
    until(|| account(&mut app).is_some_and(|(id, ..)| id == "local.claude@work") && limits(&mut app).len() == 2);
    let scene = app.scene();
    let one = rect_of(&scene, "foot-plan local.claude@work ");
    let (_, at, _) = account(&mut app).unwrap();
    let laid = limits(&mut app);
    let last = laid[1].1;
    assert_eq!([one[0], one[1], one[3]], [at[0], at[1], at[3]], "{scene}");
    assert_eq!(one[0] + one[2], last[0] + last[2], "{scene}");
    // Between the account and its first limit as well.
    let (x, y) = ((at[0] + at[2] + laid[0].1[0]) / 2, at[1] + at[3] / 2);
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {x} {y}"));
    see(&mut app, "\nusage popover ");
}

/// The computer button opens a menu over it: the computers, the one in
/// front ticked, then what adds a computer or a phone and the card of
/// them all. A computer chosen there is gone to.
#[test]
fn the_computer_button_opens_a_menu_of_the_computers_and_goes_to_the_one_chosen() {
    let pair = Pair::new();
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| !app.way("studio").is_empty());
    let this = if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" };
    assert_eq!(app.menu_from("button computers"), [this, "studio", "Add a Computer…", "Connect a Phone…", "Computers and Phones…"]);
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("menu-row ") && line.ends_with(&format!(" ticked {this}"))), "{scene}");
    let (button, menu) = (rect_of(&scene, "button computers "), rect_of(&scene, "menu shown "));
    assert!(menu[1] + menu[3] <= button[1], "{scene}");
    app.choose("studio");
    see(&mut app, "active-computer studio ");
    app.click("button computers");
    until(|| app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" ticked studio")));
    app.choose("Computers and Phones…");
    see(&mut app, "computers card ");
}
