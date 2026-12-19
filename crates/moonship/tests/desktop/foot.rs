//! The bar at the bottom of the window: Computers and Settings where the
//! Sidebar's foot had them, and after the Sidebar's edge what the plan of
//! each profile of the computer in front has left. Stand-ins tell it.
use super::*;
use crate::made_up::{agent, claude};

/// Claude Code as the window asks it what its plan has left: `USED` of its
/// week, as the profile's environment says, and a line in `plans-asked`
/// each time it is asked. Asked its version, it says it.
const PLAN: &str = r#"#!/bin/sh
[ "$1" = --version ] && { echo '2.1.352 (Claude Code)'; exit 0; }
echo "${USED-none}" >> "$HOME/plans-asked"
# Two days on, as the date program of a Mac and as that of Linux are asked.
resets=$(/bin/date -u -v+2d '+%Y-%m-%dT06:00:00+00:00' 2>/dev/null || /bin/date -u -d '+2 days' '+%Y-%m-%dT06:00:00+00:00')
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"someone@example.com","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}}}}' ;;
    *'"get_usage"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":'"$USED"',"resets_at":"'"$resets"'","scope":null,"is_active":true},{"kind":"weekly_scoped","group":"weekly","percent":41,"resets_at":"'"$resets"'","scope":{"model":{"display_name":"Opus"}},"is_active":false}]}}}}' ;;
  esac
done
"#;

/// A profile of Claude Code whose plan has `used` of its week used.
fn plan(home: &Client, id: &str, name: &str, used: u32) -> String {
    format!("[claude@{id}]\nname = {name}\nprogram = {}\nenvironment = USED={used}\n\n", home.0.join("plan").display())
}

/// Claude Code and Codex on `home`, these profiles, and a Terminal in
/// Orbit.
fn computer(home: &Client, profiles: &str) {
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
fn window(host: &Client, key: bool) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    if key {
        app.ask("focus in");
    }
    app
}

/// The chips, as the seam says them: their names, rects and words.
fn chips(app: &mut App) -> Vec<(String, [i32; 4], String)> {
    app.scene()
        .lines()
        .filter_map(|line| line.strip_prefix("foot-plan "))
        .map(|line| {
            let words: Vec<&str> = line.splitn(6, ' ').collect();
            let rect = [1, 2, 3, 4].map(|at| words[at].parse().unwrap());
            (words[0].to_owned(), rect, words[5].to_owned())
        })
        .collect()
}

/// How often a plan was asked what it has left.
fn asked(home: &Client) -> usize {
    std::fs::read_to_string(home.0.join("plans-asked")).unwrap_or_default().lines().count()
}

/// The tip under the pointer at the middle of `rect`.
fn tip_of(app: &mut App, [x, y, w, h]: [i32; 4]) -> String {
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    app.ask("tip").trim().strip_prefix("ok").unwrap_or_default().trim().replace("\\n", "\n")
}

#[test]
fn the_bar_says_what_each_plan_has_left_in_its_tone_and_a_press_opens_what_they_have_left_over_it() {
    let host = Client::new();
    computer(&host, &four(&host));
    let mut app = window(&host, true);
    until(|| chips(&mut app).len() == 3);
    let chips = chips(&mut app);
    let said: Vec<(&str, &str)> = chips.iter().map(|(id, _, words)| (id.as_str(), words.as_str())).collect();
    // In the list's order; the signed out one has none, and neither have
    // the stand-ins of the agents as installed, which tell nothing of it.
    // What is left in words, the one used up until when (0.30).
    assert_eq!(said[..2], [("local.claude@work", "plain Work 81% left"), ("local.claude@low", "waiting Low 12% left")]);
    assert!(said[2].0 == "local.claude@out" && said[2].1.starts_with("failed Out used up"), "{said:?}");
    let scene = app.scene();
    // One line along the bottom, 30 points high; the buttons on it where
    // the Sidebar's foot had them, the chips 12 points after its edge.
    let foot = rect_of(&scene, "foot bar ");
    assert_eq!(foot, [0, 1600 - 60, 2560, 60]);
    let (computers, settings) = (rect_of(&scene, "button computers "), rect_of(&scene, "button settings "));
    assert!(scene.contains(" Computers\n") && scene.contains(" Settings\n"), "{scene}");
    assert_eq!((computers[1], computers[3], settings[1], settings[2], settings[3]), (1544, 52, 1544, 52, 52));
    // Each a square sign with its tip, the bell between them (0.29).
    let bell = rect_of(&scene, "button bell ");
    assert!(computers[2] == 52 && computers[0] < bell[0] && bell[0] < settings[0], "{scene}");
    // The work's card begins at the Sidebar's edge, and ends above the bar
    // as far from it as it was from the window's edge.
    let card = rect_of(&scene, "card window ");
    assert_eq!(chips[0].1[0] + 14, card[0] + 24, "{scene}");
    assert_eq!(card[1] + card[3], foot[1] - 12, "{scene}");
    // Under the pointer, the row of the start card in words.
    // Each window, and when they start anew, however much is left.
    let tip = tip_of(&mut app, chips[0].1);
    assert!(tip.starts_with("Claude Code · Work: Week 81% left · Opus week 59% left · resets ") && !tip.ends_with(" resets "), "{tip}");
    let tip = tip_of(&mut app, chips[1].1);
    assert!(tip.starts_with("Claude Code · Low: Week 12% left · Opus week 59% left · resets "), "{tip}");
    assert!(tip_of(&mut app, chips[2].1).starts_with("Claude Code · Out: Week used up · Opus week 59% left · resets "));
    assert_eq!(tip_of(&mut app, computers), "Connect computers and phones");
    // A press opens what each has left over the bar, the one pressed shown
    // apart, and another does not put it away: it shows that one apart.
    app.click("foot-plan local.claude@low");
    see(&mut app, "\nusage popover ");
    until(|| app.scene().lines().any(|line| line.starts_with("usage-block local.claude@low ") && line.contains(" pressed")));
    app.click("foot-plan local.claude@work");
    until(|| app.scene().lines().any(|line| line.starts_with("usage-block local.claude@work ") && line.contains(" pressed")));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(app.scene().contains("\nusage popover "), "{}", app.scene());
    assert!(!app.scene().lines().any(|line| line.starts_with("usage-block local.claude@low ") && line.contains(" pressed")), "{}", app.scene());
}

#[test]
fn only_the_key_window_asks_and_not_again_before_what_it_has_is_five_minutes_old() {
    let host = Client::new();
    computer(&host, &plan(&host, "work", "Work", 19));
    let mut app = window(&host, false);
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(asked(&host), 0);
    assert!(chips(&mut app).is_empty());
    app.ask("focus in");
    until(|| chips(&mut app).len() == 1);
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
    std::fs::write(host.0.join("config/settings"), "bar = off\n").unwrap();
    let mut app = window(&host, true);
    std::thread::sleep(std::time::Duration::from_millis(800));
    let scene = app.scene();
    assert!(!scene.contains("\nfoot") && asked(&host) == 0, "{scene}");
    // As in 0.25: on the Sidebar's own foot, 24 points above the window's
    // edge, and the cards down to that edge.
    let (computers, settings) = (rect_of(&scene, "button computers "), rect_of(&scene, "button settings "));
    assert_eq!((computers[1] + computers[3] / 2, settings[1] + settings[3] / 2, settings[2]), (1600 - 48, 1600 - 48, 60));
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
    until(|| chips(&mut app).len() == 3);
    assert_eq!(rect_of(&app.scene(), "button settings ")[1], 1544);
}

#[test]
fn with_the_sidebar_hidden_the_buttons_stay_at_the_bars_start_and_a_narrow_window_folds_the_chips() {
    let host = Client::new();
    let five = four(&host) + &plan(&host, "team", "Team", 52) + &plan(&host, "spare", "Spare", 70);
    computer(&host, &five);
    let mut app = window(&host, true);
    until(|| chips(&mut app).len() == 5);
    app.click("button sidebar");
    until(|| !app.scene().contains("\nedge sidebar "));
    let scene = app.scene();
    let (computers, settings) = (rect_of(&scene, "button computers "), rect_of(&scene, "button settings "));
    // Each a square on the bar, Computers its sign alone, with its tip;
    // Issues, Scheduled Tasks and the bell between it and Settings.
    assert_eq!((computers, settings), ([30, 1544, 52, 52], [270, 1544, 52, 52]));
    assert_eq!(tip_of(&mut app, computers), "Connect computers and phones");
    assert_eq!(chips(&mut app)[0].1[0] + 14, settings[0] + settings[2] + 24);
    // Too narrow for all: those with most left go into the last chip
    // first, which tells of each, and opens what each has left over it.
    app.click("button sidebar");
    see(&mut app, "\nedge sidebar ");
    app.ask("resize 640 560");
    see(&mut app, "\nfoot-more ");
    let standing: Vec<String> = chips(&mut app).into_iter().map(|(id, ..)| id).collect();
    // Chips in words are wider: the one with least left stands, Work folds first.
    assert!(standing.contains(&"local.claude@out".to_owned()) && !standing.contains(&"local.claude@work".to_owned()), "{standing:?}");
    let more = rect_of(&app.scene(), "foot-more more ");
    assert!(more[0] + more[2] - 14 <= 1280 - 24, "{}", app.scene());
    let folded = app.scene().lines().find_map(|line| line.strip_prefix("foot-more more ")).unwrap().rsplit(' ').next().unwrap().to_owned();
    assert_eq!(folded, format!("+{}", 5 - standing.len()));
    let tip = tip_of(&mut app, more);
    assert!(tip.lines().count() == 5 - standing.len() && tip.lines().any(|line| line.starts_with("Claude Code · Work: Week 81% left")), "{tip}");
    app.click("foot-more more");
    see(&mut app, "\nusage popover ");
    assert!(!app.scene().lines().any(|line| line.starts_with("usage-block ") && line.contains(" pressed")), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nusage popover "));
    // Under 520 points, none at all; the buttons stay.
    app.ask("resize 500 560");
    until(|| !app.scene().contains("\nfoot-plan ") && !app.scene().contains("\nfoot-more "));
    assert!(app.scene().contains("\nbutton settings "));
}

#[test]
fn a_computer_brought_in_front_shows_its_plans_in_place_of_those_of_the_one_before() {
    let pair = Pair::new();
    computer(&pair.here, &plan(&pair.here, "work", "Work", 19));
    computer(&pair.there, &plan(&pair.there, "lab", "Lab", 88));
    let mut app = window(&pair.here, true);
    until(|| app.row("studio.Orbit").is_some());
    let shown = |app: &mut App| chips(app).into_iter().map(|(id, _, words)| format!("{id} {words}")).collect::<Vec<_>>();
    until(|| shown(&mut app) == ["local.claude@work plain Work 81% left"]);
    app.click("workspace studio.Orbit");
    see(&mut app, "active-computer studio ");
    until(|| shown(&mut app) == ["studio.claude@lab waiting Lab 12% left"]);
    app.click("workspace local.Orbit");
    see(&mut app, "active-computer local ");
    until(|| shown(&mut app) == ["local.claude@work plain Work 81% left"]);
    // Each was asked once: back within five minutes, what was read stands.
    assert_eq!((asked(&pair.here), asked(&pair.there)), (1, 1));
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
    until(|| chips(&mut app).len() == 1);
    app.click("workspace studio.Orbit");
    see(&mut app, "active-computer studio ");
    until(|| chips(&mut app).is_empty());
    // Each line of the test comes with a wake, at which the bar is tended,
    // as what the plans have left comes with one; a move of the pointer is
    // no wake.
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
fn another_computer_in_front_shows_its_own_plans_and_one_of_before_none() {
    let pair = Pair::new();
    computer(&pair.there, &plan(&pair.there, "work", "Work", 19));
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("focus in");
    until(|| chips(&mut app).len() == 1);
    assert_eq!(chips(&mut app)[0].0, "studio.claude@work");
    assert_eq!(asked(&pair.there), 1);
    drop(app);

    let pair = Pair::earlier("0.24");
    computer(&pair.there, &plan(&pair.there, "work", "Work", 19));
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("focus in");
    std::thread::sleep(std::time::Duration::from_millis(800));
    // Its bar, with no chips; it was asked nothing of profiles or plans.
    let scene = app.scene();
    assert!(scene.contains("\nfoot bar ") && !scene.contains("\nfoot-plan ") && !scene.contains("\nfoot-more "), "{scene}");
    assert!(!pair.here.0.join("asked-of-earlier").exists() && asked(&pair.there) == 0);
}

/// An agent that works until it reads a line, and is done then.
const WORKS: &str = r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=done\033\\'; exec cat";

/// The cup at the bar's end, and whether it is a button or a sign.
fn cup(app: &mut App) -> Option<([i32; 4], String)> {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("foot-awake awake "))?;
    Some((rect_of(line, "foot-awake awake "), line.rsplit(' ').next().unwrap().to_owned()))
}

fn alive(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().unwrap().success()
}

#[test]
fn this_computer_kept_awake_shows_a_cup_whose_menu_turns_it_off() {
    let host = Client::new();
    let held = awake(&host);
    computer(&host, "");
    let mut app = window(&host, true);
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert!(cup(&mut app).is_none() && held().is_empty(), "{}", app.scene());
    // An agent at work: the Core holds, and the cup says so, a button at
    // the bar's end, its mark 12 points before the window's edge.
    let agent = host.ok(&["open", "--", "sh", "-c", WORKS]).trim().to_owned();
    until(|| cup(&mut app).is_some());
    let (rect, kind) = cup(&mut app).unwrap();
    // With its word, Awake, the chip's own air after it (0.30).
    assert_eq!((kind.as_str(), rect[0] + rect[2] - 14, rect[1], rect[3]), ("button", 2560 - 24, 1544, 52));
    until(|| held().len() == 1);
    let hold = held()[0].clone();
    assert_eq!(tip_of(&mut app, rect), "Kept awake while agents work");
    // Its menu: the one in force ticked. Never ends the hold at once and
    // writes the setting; the cup goes.
    app.click("foot-awake awake");
    until(|| app.menu() == ["While Agents Work", "Never"]);
    assert!(app.scene().contains("\ncontext-holds 0 0 0 0 0 While Agents Work\n"), "{}", app.scene());
    app.ask("context-choose Never");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).unwrap_or_default().contains("awake = off\n"));
    until(|| cup(&mut app).is_none() && !alive(&hold));
    // Turned on again, in the file as on the Settings card: back while the
    // agent works.
    std::fs::write(host.0.join("config/settings"), "awake = agents\n").unwrap();
    until(|| cup(&mut app).is_some() && held().len() == 2);
    let hold = held()[1].clone();
    // The agent stopped: the computer is held a while more, and the cup
    // stands while it is; then both go.
    host.ok(&["write", &agent, "\r"]);
    let stopped = std::time::Instant::now();
    std::thread::sleep(std::time::Duration::from_millis(1000));
    assert!(cup(&mut app).is_some() && alive(&hold), "{}", app.scene());
    until(|| cup(&mut app).is_none());
    assert!(!alive(&hold) && stopped.elapsed() >= std::time::Duration::from_millis(AWAKE_AFTER), "{:?}", stopped.elapsed());
}

#[test]
fn another_computer_kept_awake_shows_its_cup_as_a_sign_and_one_of_before_none() {
    for version in [None, Some("0.25")] {
        let (pair, held) = Pair::kept_awake(version);
        computer(&pair.here, "");
        computer(&pair.there, "");
        let mut app = window(&pair.here, true);
        until(|| app.row("studio.Orbit").is_some());
        app.click("workspace studio.Orbit");
        see(&mut app, "active-computer studio ");
        let agent = pair.there.ok(&["open", "--", "sh", "-c", WORKS]).trim().to_owned();
        // It holds over there either way.
        until(|| held().len() == 1);
        if version.is_some() {
            std::thread::sleep(std::time::Duration::from_millis(800));
            assert!(cup(&mut app).is_none(), "{}", app.scene());
            continue;
        }
        until(|| cup(&mut app).is_some());
        let (rect, kind) = cup(&mut app).unwrap();
        assert_eq!(kind, "sign");
        assert_eq!(tip_of(&mut app, rect), "studio is kept awake while its agents work");
        // Its setting is its own: a press asks nothing of it.
        app.click("foot-awake awake");
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(app.menu().is_empty(), "{}", app.scene());
        // This computer in front, where nothing works: none.
        app.click("workspace local.Orbit");
        see(&mut app, "active-computer local ");
        until(|| cup(&mut app).is_none());
        // Its agent stopped: the sign stands while that computer is held,
        // and goes as the hold ends.
        app.click("workspace studio.Orbit");
        see(&mut app, "active-computer studio ");
        until(|| cup(&mut app).is_some());
        let hold = held()[0].clone();
        pair.there.ok(&["write", &agent, "\r"]);
        let stopped = std::time::Instant::now();
        std::thread::sleep(std::time::Duration::from_millis(1000));
        assert!(cup(&mut app).is_some() && alive(&hold), "{}", app.scene());
        until(|| cup(&mut app).is_none());
        assert!(!alive(&hold) && stopped.elapsed() >= std::time::Duration::from_millis(AWAKE_AFTER), "{:?}", stopped.elapsed());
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

/// A Terminal opened in the home folder makes Home a workspace of the
/// list: a server outside every Terminal counts by a folder below the home
/// folder that is a project's, and the home folder itself makes none the
/// work's, as it would every daemon that works under it.
#[test]
fn a_workspace_at_home_makes_no_server_that_works_under_the_home_folder_the_works() {
    let host = Client::new();
    computer(&host, "");
    terminal_in(&host, "", "Home");
    let in_project = Serving::python(&host.0.join("Orbit/web"));
    let daemon = Serving::java(&host, &host.0.join("daemons"));
    let mut app = window(&host, true);
    until(|| app.row("local.Home").is_some());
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
    // At the bar's end, its words 12 points before the window's edge.
    assert_eq!((rect[0] + rect[2] - 14, rect[1], rect[3]), (2560 - 24, 1544, 52));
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
        app.click("workspace studio.Orbit");
        see(&mut app, "active-computer studio ");
        // Its own Terminals and folders decide there: the stray one is in
        // its project, the other's is in neither.
        until(|| servers(&mut app).is_some_and(|(_, words)| words == "2 servers"));
        let (rect, _) = servers(&mut app).unwrap();
        assert!(tip_of(&mut app, rect).contains(&format!("Python on {there}")));
    }
}
