//! Agents asleep in the window: the last screen in grey with its bar, what
//! puts them to sleep and wakes them, and what does not.
use super::closing::{press_offer, toasts};
use super::*;
use crate::made_up::{codex_conversation, now};

const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
/// "Put to Sleep" and "Put Quiet Agents to Sleep" of the File menu.
const SLEEP: &str = "command 309";
const QUIET: &str = "command 310";
/// What is said of one whose folder went, and of one whose program did.
const GONE: &str = "Its folder is no longer there.";
const REMOVED: &str = "Codex is not installed any more.";

/// Codex as far as sleep goes: it tells by itself how its conversation goes
/// on (OSC 7577), says again what it said last there, and works at each line
/// it is given, until one says that it is done. Its conversation is a file of
/// the title and those words.
const CODEX: &str = r#"#!/bin/sh
encoded() { printf %s "$1" | base64 | tr -d '\n'; }
id=${2:-$CONVERSATION}
echo "codex $* in ${PWD##*/}" >> "$HOME/started"
{ read -r title; read -r said; read -r more; } < "$HOME/conversations/$id"
printf '\033]0;%s\007' "$title"
report="pid=$$:time=$(date +%s):argv=$(encoded codex),$(encoded resume),$(encoded "$id")"
signed=$(printf '%s:%s' "$report" "$OSC7577_TOKEN" | (if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi) | cut -c1-64)
printf '\033]7577;%s:mac=%s\033\\\033[?2004h' "$report" "$signed"
for n in 1 2 3 4 5 6 7 8 9; do echo "$n $title: what it did there, as long as a line of a Terminal is wide and a little longer"; done
echo "$said"
[ -z "$more" ] || echo "$more"
printf '\033]7501;state=idle:app=codex:msg=%s\007' "$(encoded "$said")"
while read -r line; do
    echo "heard <$line>"
    case $line in done) set -- done "All done." ;; *) set -- working "On it" ;; esac
    printf '\033]7501;state=%s:app=codex:msg=%s\007' "$1" "$(encoded "$2")"
done
"#;

/// A computer with Codex, the stand-in, and one Terminal of a shell.
fn computer() -> Client {
    let host = Client::new();
    furnish(&host);
    github_fixture(&host);
    host
}

fn furnish(host: &Client) {
    install_in(host, "codex", CODEX);
    std::fs::create_dir_all(host.0.join("conversations")).unwrap();
}

/// An agent in a tab of its own in a folder, that said something and waits
/// for no one. `more` is a line it says after that.
fn agent(host: &Client, folder: &str, title: &str, said: &str, more: &str) -> String {
    let id = format!("0195f3a2-c4d6-7e8f-9a0b-{:012x}", std::fs::read_dir(host.0.join("conversations")).unwrap().count() + 1);
    goes_on(host, folder, &id, title, said, more)
}

/// The same in a conversation of this name.
fn goes_on(host: &Client, folder: &str, id: &str, title: &str, said: &str, more: &str) -> String {
    std::fs::write(host.0.join("conversations").join(id), format!("{title}\n{said}\n{more}\n")).unwrap();
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let opened = host.command(&["open", "--tab", "--", "codex"]).current_dir(path).env("CONVERSATION", id).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let terminal = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    until(|| host.ok(&["read", &terminal]).contains(said));
    terminal
}

/// The place of what a line of the scene names, in pixels.
#[track_caller]
fn place(scene: &str, name: &str) -> [i32; 4] {
    let line = scene.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(' ')).unwrap_or_else(|| panic!("no {name} in {scene}"));
    let mut numbers = line.split(' ').map(|n| n.parse().unwrap());
    std::array::from_fn(|_| numbers.next().unwrap())
}

/// The words after the place of what a line of the scene names.
fn told(scene: &str, name: &str) -> Option<String> {
    let line = scene.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))?;
    Some(line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned())
}

#[track_caller]
fn bar_says(app: &mut App, id: &str, wanted: &str) {
    let deadline = patience();
    loop {
        let scene = app.scene();
        let bar = told(&scene, &format!("sleeping-bar {id}"));
        if bar.as_deref() == Some(wanted) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "the bar of {id} says {bar:?}, not {wanted:?}: {scene}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Puts the agent of a Terminal that is in sight to sleep by the menu bar's
/// command, and waits for its bar.
#[track_caller]
fn put(app: &mut App, host: &Client, id: &str) {
    host.ok(&["focus", id]);
    see(app, &format!("\npane-keys {id} "));
    app.ask(SLEEP);
    until(|| app.scene().contains(&format!("\nsleeping-bar {id} ")) || app.scene().contains(&format!("\nsleeping-fade {id} ")));
}

fn window(host: &Client, wide: u32, high: u32) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask(&format!("resize {wide} {high}"));
    app.ask("focus in");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app
}

/// The darkest and the lightest point of a place in a picture of the window,
/// of 255.
fn lights((across, _, rgba): &(usize, usize, Vec<u8>), [x, y, wide, high]: [i32; 4]) -> (i32, i32) {
    let points = (y..y + high).flat_map(|y| (x..x + wide).map(move |x| (y as usize * across + x as usize) * 4));
    let lights: Vec<i32> = points.map(|at| rgba[at..at + 3].iter().map(|&part| i32::from(part)).sum::<i32>() / 3).collect();
    (*lights.iter().min().unwrap(), *lights.iter().max().unwrap())
}

fn picture(app: &mut App, host: &Client) -> (usize, usize, Vec<u8>) {
    let frame = host.0.join("frame.png");
    app.ask(&format!("frame {}", frame.display()));
    ::desktop::png::read(&frame).unwrap()
}

/// Five agents in one tab: three side by side, about 900, 340 and 180
/// points wide in a window of 1808 by 1000, and under the first one that is
/// about 100 points high and one of less than 60.
fn side_by_side(host: &Client) -> [String; 5] {
    let ids = [("Fix the login", "Fixed the login test."), ("Write the guide", "Two parts are written."), ("Sort the list", "It is sorted."), ("Name the socket", "It has a name."), ("Try the build", "It builds.")];
    let ids = ids.map(|(title, said)| agent(host, "Orbit", title, said, ""));
    let [wide, middle, narrow, low, least] = &ids;
    host.ok(&["join", middle, wide, "right"]);
    host.ok(&["join", narrow, middle, "right"]);
    host.ok(&["join", low, wide, "down"]);
    host.ok(&["join", least, low, "down"]);
    for (id, side, at) in [(wide, "right", "61"), (middle, "right", "86"), (wide, "down", "74"), (low, "down", "90")] {
        host.ok(&["divide", id, side, at]);
    }
    host.ok(&["focus", wide]);
    ids
}

/// Without the panel at its right.
fn without_panel(app: &mut App) {
    if app.scene().contains("\npanel right ") {
        app.ask("command 79");
        until(|| !app.scene().contains("\npanel right "));
    }
}

/// Every sleeping Pane in sight has its last screen in grey and one bar over
/// its foot, as wide as it is. Where there is little room the message goes
/// first and then the heading, and the button never; in a low one the bar is
/// as low as a line, and in one lower still there is the grey alone.
#[test]
fn every_sleeping_pane_is_faded_with_one_bar() {
    let host = computer();
    let ids = side_by_side(&host);
    let mut app = window(&host, 1808, 1000);
    without_panel(&mut app);
    see(&mut app, &format!("\npane {} ", ids[0]));
    app.ask("appearance dark");
    app.ask("theme dark");
    // The words of the first, between its edge and where its bar will be.
    let words = |app: &mut App| {
        let [x, y, ..] = place(&app.scene(), &format!("pane {}", ids[0]));
        [x, y, 600, 300]
    };
    app.still();
    let at = words(&mut app);
    let awake = lights(&picture(&mut app, &host), at);
    assert!(!app.scene().contains("\nsleeping-"), "{}", app.scene());
    for id in &ids {
        put(&mut app, &host, id);
    }
    // It is in front as it was: one behind another is dimmer.
    host.ok(&["focus", &ids[0]]);
    see(&mut app, &format!("\npane-keys {} ", ids[0]));
    let asleep = lights(&picture(&mut app, &host), at);
    assert!((asleep.0 - awake.0).abs() < 4 && asleep.1 < awake.1 * 6 / 10 && asleep.1 > awake.1 * 3 / 10, "dark: {awake:?} to {asleep:?}");
    app.ask("appearance light");
    app.ask("theme light");
    let pale = lights(&picture(&mut app, &host), at);
    assert!(pale.1 > 250 && pale.0 > 110, "the text in light turned {pale:?}");
    // At each width and height, by the usual text and by the largest.
    let looks = |app: &mut App, by: f64| {
        let scene = app.scene();
        let points = |points: f64| (points * by * 2.).round() as i32;
        for (at, id) in ids.iter().enumerate() {
            let pane = place(&scene, &format!("pane {id}"));
            let (wide, high) = (pane[2] / 2, pane[3] / 2);
            let expected = [(880..920, 500..700), (330..360, 800..900), (160..200, 800..900), (880..920, 90..120), (880..920, 30..60)];
            assert!(expected[at].0.contains(&wide) && expected[at].1.contains(&high), "{id} is {wide} by {high}");
            assert_eq!(scene.matches(&format!("\nsleeping-fade {id} ")).count(), 1, "{scene}");
            assert_eq!(place(&scene, &format!("sleeping-fade {id}")), pane);
            let bars = scene.matches(&format!("\nsleeping-bar {id} ")).count();
            if high < 60 {
                assert_eq!(bars, 0, "{scene}");
                continue;
            }
            assert_eq!(bars, 1, "{scene}");
            let height = points(if high < 120 { 28. } else { 40. });
            assert_eq!(place(&scene, &format!("sleeping-bar {id}")), [pane[0], pane[1] + pane[3] - height, pane[2], height]);
            let said = if wide < 200 { "asleep | " } else if wide < 360 { "asleep | Asleep" } else { "asleep | Asleep | Press Return to wake it" };
            assert_eq!(told(&scene, &format!("sleeping-bar {id}")).as_deref(), Some(said), "{id}, {wide} points wide");
            let button = place(&scene, &format!("sleeping-button {id}"));
            assert!(button[0] > pane[0] + points(30.) && button[0] + button[2] == pane[0] + pane[2] - points(12.), "{button:?} in {pane:?}");
            assert_eq!(button[1] - (pane[1] + pane[3] - height), (height - button[3]) / 2, "{button:?} in {pane:?}");
        }
    };
    looks(&mut app, 1.);
    (0..20).for_each(|_| drop(app.ask("bigger")));
    looks(&mut app, 20. / 14.);
    // With another tab in front there is none.
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane 1 ");
    assert!(!app.scene().contains("\nsleeping-"), "{}", app.scene());
}

/// What is typed at a sleeper goes nowhere, and lights the words that say
/// what wakes it; a look, a click and the wheel wake nothing. Return wakes
/// it once, and is not typed there, nor is a second one right after.
#[test]
fn return_wakes_it_and_nothing_else_that_is_done_there_does_or_is_typed() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let other = agent(&host, "Orbit", "Write the guide", "Two parts are written.", "");
    let mut app = window(&host, 1280, 800);
    put(&mut app, &host, &login);
    bar_says(&mut app, &login, "asleep | Asleep | Press Return to wake it");
    let [x, y, wide, high] = place(&app.scene(), &format!("pane {login}"));
    app.ask(&format!("click {} {}", x + wide / 2, y + high / 2));
    app.ask(&format!("wheel {} {} 3", x + wide / 2, y + high / 2));
    host.ok(&["focus", &other]);
    see(&mut app, &format!("\npane-keys {other} "));
    host.ok(&["focus", &login]);
    see(&mut app, &format!("\npane-keys {login} "));
    let dim = |app: &mut App| bar_says(app, &login, "asleep | Asleep | Press Return to wake it");
    let lit = |app: &mut App| bar_says(app, &login, "asleep lit | Asleep | Press Return to wake it");
    dim(&mut app);
    for typed in ["commit leaked", "paste leaked", "key down 0 0 61 61 41", "key down 24 20000 0d 0d 0d", "command 14"] {
        app.ask(typed);
        lit(&mut app);
        dim(&mut app);
    }
    // Its words can be chosen and copied.
    app.ask("select-all");
    assert!(app.ask("copy").contains("Fixed the login test."));
    std::fs::write(host.0.join("r/play-wake"), "1200").unwrap();
    send_key(&mut app, RETURN, 0);
    bar_says(&mut app, &login, "waking | Waking…");
    assert!(!app.scene().contains(&format!("\nsleeping-button {login} ")), "{}", app.scene());
    agent_reads(&mut app, &format!("local.{login}"), "waking front now Fix the login | Waking…");
    send_key(&mut app, RETURN, 0);
    app.ask("commit leaked");
    until(|| !app.scene().contains("\nsleeping-"));
    assert!(!rows_of(&host, &login).contains("heard"), "{}", host.ok(&["read", &login]));
    app.ask("commit go on");
    send_key(&mut app, RETURN, 0);
    until_written(&host, &login, "heard <go on>");
    // Its button does as Return does, in whichever Pane it is.
    host.ok(&["join", &other, &login, "right"]);
    put(&mut app, &host, &other);
    host.ok(&["focus", &login]);
    see(&mut app, &format!("\npane-keys {login} "));
    app.click(&format!("sleeping-button {other}"));
    until(|| !app.scene().contains("\nsleeping-"));
    see(&mut app, &format!("\npane-keys {other} "));
}

/// It says why it did not wake, and tries again.
#[test]
fn one_that_did_not_wake_says_why_and_tries_again() {
    let host = computer();
    let login = agent(&host, "Atlas", "Fix the login", "Fixed the login test.", "");
    let mut app = window(&host, 1280, 800);
    put(&mut app, &host, &login);
    std::fs::rename(host.0.join("Atlas"), host.0.join("Away")).unwrap();
    send_key(&mut app, RETURN, 0);
    bar_says(&mut app, &login, &format!("not-woken | It did not wake | {GONE}"));
    see(&mut app, &format!(" Fix the login | It did not wake: {GONE}\n"));
    assert_eq!(told(&app.scene(), &format!("sleeping-button {login}")).as_deref(), Some("Try Again"));
    std::fs::rename(host.0.join("Away"), host.0.join("Atlas")).unwrap();
    app.click(&format!("sleeping-button {login}"));
    until(|| !app.scene().contains("\nsleeping-"));
}

/// The rows of the menu that is open, each with its key and with what it
/// says under its name.
fn menu_rows(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let mut rows: Vec<String> = Vec::new();
    for line in scene.lines() {
        if let Some(row) = line.strip_prefix("menu-row ") {
            rows.push(row.splitn(6, ' ').nth(5).unwrap().to_owned());
        } else if let Some(said) = line.strip_prefix("menu-line ") {
            rows.last_mut().unwrap().push_str(&format!(" / {}", said.split_once(' ').unwrap().1));
        }
    }
    rows
}

/// The row of sleep in the menu of what is named so, and the one under it.
#[track_caller]
fn offered(app: &mut App, what: &str) -> [String; 2] {
    app.menu_of(what);
    let rows = menu_rows(app);
    let at = rows.iter().position(|row| row.contains("Put to Sleep") || row.contains("Rows to Sleep") || row.contains("Wake")).unwrap_or_else(|| panic!("{what} has none: {rows:#?}"));
    send_key(app, ESCAPE, 0);
    until(|| !app.scene().contains("\nmenu shown "));
    [rows[at].clone(), rows.get(at + 1).cloned().unwrap_or_default()]
}

/// An agent that says it is in a state, with nothing behind it that could
/// be opened again.
fn state(host: &Client, folder: &str, state: &str, word: &str, title: &str) -> String {
    agent_in(host, folder, &[(state, word, title)])
}

/// "Put to Sleep" stands right above what closes or puts away, in every menu
/// of an agent, and says why where it cannot be now: for a moment at its
/// right, and what lasts under it. A sleeper has "Wake" there. A shell has
/// neither.
#[test]
fn the_menu_offers_it_where_it_can_be_done_and_says_why_not() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let works = state(&host, "Orbit", "working", "Reading", "Write the guide");
    let asks = state(&host, "Orbit", "blocked", "May I?", "Sort the list");
    let new = state(&host, "Orbit", "idle", "", "Name the socket");
    let mut app = window(&host, 1280, 860);
    host.ok(&["focus", &login]);
    see(&mut app, &format!("\npane-keys {login} "));
    let close = if cfg!(target_os = "linux") { "Close | Ctrl+Shift+W" } else { "Close | ⌘W" };
    let row = |id: &str| format!("agent local.{id}");
    for what in [row(&login), format!("tab {login}"), format!("pane {login}")] {
        assert_eq!(offered(&mut app, &what), ["Put to Sleep", close], "{what}");
    }
    assert_eq!(offered(&mut app, &row(&works)), ["off Put to Sleep | Working", close]);
    assert_eq!(offered(&mut app, &row(&asks)), ["off Put to Sleep | Asks You", close]);
    assert_eq!(offered(&mut app, &row(&new)), ["off Put to Sleep / It has no conversation yet.", close]);
    app.menu_of("tab 1");
    assert!(!menu_rows(&mut app).iter().any(|row| row.contains("Sleep") || row.contains("Wake")), "{:?}", menu_rows(&mut app));
    send_key(&mut app, ESCAPE, 0);
    // Of a workspace it is above Archive, and for all its agents that can.
    assert_eq!(offered(&mut app, "workspace local.Orbit")[0], "Put to Sleep");
    // One press, and "Wake" stands in the same place.
    app.menu_of(&row(&login));
    app.choose("Put to Sleep");
    until(|| toasts(&mut app) == ["“Fix the login” is asleep. About 640 MB is free again. | Undo"]);
    for what in [row(&login), format!("tab {login}"), format!("pane {login}")] {
        assert_eq!(offered(&mut app, &what), ["Wake", close], "{what}");
    }
    // Its Terminal takes nothing: there is no Paste.
    assert!(!app.menu_of(&format!("pane {login}")).contains(&"Paste".to_owned()));
    app.choose("Wake");
    until(|| !app.scene().contains("\nsleeping-"));
    assert_eq!(offered(&mut app, &row(&login))[0], "Put to Sleep");
}

/// Several go to sleep at one press and with no question: those that would
/// lose something stay awake, and the notice says how many. Its Undo wakes
/// the others.
#[test]
fn a_workspace_and_chosen_rows_sleep_at_one_press_and_undo_wakes_them() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let guide = agent(&host, "Orbit", "Write the guide", "Two parts are written.", "");
    let server = agent(&host, "Orbit", "Try the server", "It listens.", r#"lost: {"kind":"runs","names":["npm"],"count":1}"#);
    let atlas = agent(&host, "Atlas", "Sort the list", "It is sorted.", "");
    let mut app = window(&host, 1280, 860);
    let sleeping = |app: &mut App| [&login, &guide, &server, &atlas].map(|id| agent_row(app, &format!("local.{id}")).is_some_and(|row| row.starts_with("asleep ")));
    until(|| [&login, &guide, &server].iter().all(|id| agent_row(&mut app, &format!("local.{id}")).is_some()));
    app.menu_of("workspace local.Orbit");
    app.choose("Put to Sleep");
    until(|| toasts(&mut app) == ["2 agents are asleep. About 1.2 GB is free again. 1 stays awake, or something would be lost. | Undo"]);
    assert!(!app.scene().contains("\nsleep card "), "{}", app.scene());
    assert_eq!(sleeping(&mut app)[..3], [true, true, false], "{}", app.scene());
    press_offer(&mut app);
    until(|| sleeping(&mut app)[..3] == [false; 3]);
    until(|| agent_row(&mut app, &format!("local.{login}")).is_some_and(|row| row.starts_with("quiet ")));
    // Rows chosen, one of another project among them.
    for (at, id) in [&guide, &atlas].iter().enumerate() {
        super::list::press_with_command(&mut app, &format!("agent local.{id}"));
        until(|| super::list::chosen(&mut app).as_deref() == Some(if at == 0 { "1" } else { "2" }));
    }
    app.click("button list-chosen-more");
    until(|| !app.menu().is_empty());
    assert_eq!(app.menu(), ["Snooze…", "Put 2 Rows to Sleep"]);
    app.choose("Put 2 Rows to Sleep");
    until(|| toasts(&mut app) == ["2 agents are asleep. About 1.2 GB is free again. | Undo"]);
    assert!(super::list::chosen(&mut app).is_none(), "{}", app.scene());
    assert_eq!(sleeping(&mut app), [false, true, false, true], "{}", app.scene());
    press_offer(&mut app);
    until(|| sleeping(&mut app) == [false; 4]);
}

/// "Put Quiet Agents to Sleep" is for each that can but the one in front,
/// and says so where there is none.
#[test]
fn quiet_agents_sleep_but_the_one_in_front() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let guide = agent(&host, "Orbit", "Write the guide", "Two parts are written.", "");
    let atlas = agent(&host, "Atlas", "Sort the list", "It is sorted.", "");
    let works = state(&host, "Orbit", "working", "Reading", "Name the socket");
    let mut app = window(&host, 1280, 860);
    host.ok(&["focus", &login]);
    see(&mut app, &format!("\npane-keys {login} "));
    until(|| app.row("local.Atlas").is_some());
    app.ask(QUIET);
    until(|| toasts(&mut app) == ["2 agents are asleep. About 1.2 GB is free again. | Undo"]);
    let state = |app: &mut App, id: &str| agent_row(app, &format!("local.{id}")).unwrap().split(' ').next().unwrap().to_owned();
    assert_eq!([&login, &guide, &works].map(|id| state(&mut app, id)), ["quiet", "asleep", "working"], "{}", app.scene());
    assert_eq!(app.row("local.Atlas").unwrap().state, "asleep", "{atlas}: {}", app.scene());
    app.ask(QUIET);
    until(|| toasts(&mut app).iter().any(|toast| toast == "No quiet agent here can be put to sleep."));
    // A computer's own menu has it above Disconnect, off while none is.
    app.menu_of("computer local");
    assert!(menu_rows(&mut app).iter().any(|row| row == "off Put Quiet Agents to Sleep"), "{:?}", menu_rows(&mut app));
    send_key(&mut app, ESCAPE, 0);
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane-keys 1 ");
    app.menu_of("computer local");
    app.choose("Put Quiet Agents to Sleep");
    until(|| state(&mut app, &login) == "asleep");
}

/// An answer that nobody has looked at stays marked as such: the moon comes
/// once it was seen.
#[test]
fn an_unread_answer_keeps_its_tick() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let mut app = window(&host, 1280, 860);
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane-keys 1 ");
    // It works, and is done out of sight.
    let named = format!("local.{login}");
    host.ok(&["write", &login, "go on\r"]);
    until(|| agent_row(&mut app, &named).is_some_and(|row| row.starts_with("working ")));
    host.ok(&["write", &login, "done\r"]);
    until(|| agent_row(&mut app, &named).is_some_and(|row| row.starts_with("done ")));
    app.menu_of(&format!("agent {named}"));
    app.choose("Put to Sleep");
    until(|| toasts(&mut app).iter().any(|toast| toast.starts_with("“Fix the login” is asleep.")));
    agent_reads(&mut app, &named, "done back now Fix the login | Asleep · All done.");
    host.ok(&["focus", &login]);
    agent_reads(&mut app, &named, "asleep front now Fix the login | Asleep · All done.");
    bar_says(&mut app, &login, "asleep | Asleep | Press Return to wake it");
}

/// Search finds a sleeper by that word, in English and in Turkish. Going
/// there wakes nothing.
#[test]
fn search_finds_a_sleeper_and_does_not_wake_it() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let guide = agent(&host, "Orbit", "Write the guide", "Two parts are written.", "");
    let mut app = window(&host, 1280, 860);
    put(&mut app, &host, &login);
    host.ok(&["focus", &guide]);
    see(&mut app, &format!("\npane-keys {guide} "));
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch ");
    for word in ["asleep", "uykuda"] {
        app.ask("select-all");
        app.ask(&format!("commit {word}"));
        until(|| app.picks().iter().any(|pick| pick.starts_with("*Fix the login")));
        let picks = app.picks();
        assert!(!picks.iter().any(|pick| pick.contains("Write the guide")), "{picks:#?}");
    }
    send_key(&mut app, RETURN, 0);
    see(&mut app, &format!("\npane-keys {login} "));
    bar_says(&mut app, &login, "asleep | Asleep | Press Return to wake it");
}

/// A snoozed row is brought back, which wakes nobody: its agent sleeps on.
#[test]
fn a_snoozed_row_is_brought_back_and_never_woken() {
    let host = computer();
    let atlas = agent(&host, "Atlas", "Sort the list", "It is sorted.", "");
    let mut app = window(&host, 1280, 860);
    put(&mut app, &host, &atlas);
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane-keys 1 ");
    let row = format!("agent local.{atlas}");
    app.menu_of(&row);
    app.choose("Snooze…");
    until(|| app.menu().first().is_some_and(|item| item.starts_with("In 1 Hour")));
    let hour = app.menu()[0].clone();
    app.choose(&hour);
    see(&mut app, " Snoozed 1\n");
    let shelf = app.scene().lines().find(|line| line.starts_with("list-shelf ")).unwrap().split(' ').take(2).collect::<Vec<_>>().join(" ");
    app.click(&shelf);
    let menu = app.menu_of(&row);
    assert!(menu.contains(&"Bring Back Now".to_owned()) && menu.contains(&"Wake".to_owned()) && !menu.iter().any(|item| item == "Wake Now"), "{menu:?}");
    app.choose("Bring Back Now");
    until(|| !app.scene().contains(" Snoozed 1\n"));
    agent_reads(&mut app, &format!("local.{atlas}"), "asleep back now Sort the list | Asleep · It is sorted.");
}

/// What one would lose is asked about first, and nothing beside it: Cancel
/// leaves it awake, and "Put to Sleep" puts it to sleep.
#[test]
fn one_that_would_lose_something_is_asked_about_first() {
    let host = computer();
    let server = agent(&host, "Orbit", "Try the server", "It listens.", r#"lost: {"kind":"runs","names":["npm"],"count":1}"#);
    let mut app = window(&host, 1280, 800);
    host.ok(&["focus", &server]);
    see(&mut app, &format!("\npane-keys {server} "));
    app.ask(SLEEP);
    see(&mut app, "\nsleep card ");
    let scene = app.scene();
    assert!(scene.contains("Put “Try the server” to Sleep?") && scene.contains("npm is still running, and ends."), "{scene}");
    app.click("sleep cancel");
    until(|| !app.scene().contains("\nsleep card "));
    assert!(!app.scene().contains("\nsleeping-") && toasts(&mut app).is_empty(), "{}", app.scene());
    app.ask(SLEEP);
    see(&mut app, "\nsleep card ");
    app.click("sleep confirm");
    bar_says(&mut app, &server, "asleep | Asleep | Press Return to wake it");
}

/// On another computer one sleeps and wakes as here, by its row or in front.
/// While that computer is away its own line stands there, over the same grey
/// and with no bar, and Return wakes nobody.
#[test]
fn an_agent_of_another_computer_sleeps_there_and_has_no_bar_while_that_is_away() {
    let pair = Pair::new();
    furnish(&pair.there);
    let login = agent(&pair.there, "Orbit", "Fix the login", "Fixed the login test.", "");
    pair.there.ok(&["focus", "1"]);
    let mut app = super::computers::both(&pair);
    let name = format!("studio.{login}");
    let state = |app: &mut App| agent_row(app, &name).map(|row| row.split(' ').next().unwrap().to_owned());
    until(|| state(&mut app).as_deref() == Some("quiet"));
    assert_eq!(app.menu_of(&format!("agent {name}")).last().map(String::as_str), Some("Put to Sleep"));
    app.choose("Put to Sleep");
    until(|| toasts(&mut app) == ["“Fix the login” is asleep. About 640 MB is free again. | Undo"]);
    agent_reads(&mut app, &name, "asleep back now Fix the login | Asleep · Fixed the login test.");
    see(&mut app, "active-computer local ");
    assert_eq!(app.menu_of(&format!("agent {name}")).last().map(String::as_str), Some("Wake"));
    app.choose("Wake");
    until(|| state(&mut app).as_deref() == Some("quiet"));
    app.menu_of("computer studio");
    app.choose("Put Quiet Agents to Sleep");
    until(|| state(&mut app).as_deref() == Some("asleep"));
    app.click(&format!("agent {name}"));
    see(&mut app, "active-computer studio ");
    bar_says(&mut app, &login, "asleep | Asleep | Press Return to wake it");
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.scene().contains("\nlink "));
    assert!(app.scene().contains(&format!("\npane {login} ")) && !app.scene().contains("\nsleeping-"), "{}", app.scene());
    send_key(&mut app, RETURN, 0);
    app.still();
    assert!(app.scene().contains("\nlink ") && toasts(&mut app).iter().all(|toast| toast.starts_with("“")), "{}", app.scene());
    pair.run(&["bridge", "connect", "studio"]);
    bar_says(&mut app, &login, "asleep | Asleep | Press Return to wake it");
    send_key(&mut app, RETURN, 0);
    until(|| state(&mut app).as_deref() == Some("quiet") && !app.scene().contains("\nsleeping-"));
}

/// Asked to go on with a conversation that sleeps, its tab comes in front and
/// it wakes: nothing starts twice. Found in Search it is gone to, as any tab.
#[test]
fn a_conversation_to_resume_that_sleeps_is_gone_to_and_wakes() {
    let host = computer();
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    let id = codex_conversation(&host.0, folder.to_str().unwrap(), "Rename the socket", now(), 1);
    let socket = goes_on(&host, "Orbit", &id, "Rename the socket", "It has a name.", "");
    let mut app = window(&host, 1280, 860);
    put(&mut app, &host, &socket);
    let row = "Rename the socket | Codex | Open";
    let shell_first = |app: &mut App| {
        host.ok(&["focus", "1"]);
        see(app, "\npane-keys 1 ");
    };
    shell_first(&mut app);
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch ");
    app.ask("commit @socket");
    until(|| app.picks().contains(&format!("*{row}")));
    send_key(&mut app, RETURN, 0);
    see(&mut app, &format!("\npane-keys {socket} "));
    app.still();
    bar_says(&mut app, &socket, "asleep | Asleep | Press Return to wake it");
    shell_first(&mut app);
    std::fs::write(host.0.join("r/play-wake"), "1200").unwrap();
    app.ask("command 83");
    until(|| app.picks().contains(&format!("*{row}")));
    send_key(&mut app, RETURN, 0);
    see(&mut app, &format!("\npane-keys {socket} "));
    bar_says(&mut app, &socket, "waking | Waking…");
    until(|| !app.scene().contains("\nsleeping-"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

/// An agent that sleeps in the project's folder, with a file there that
/// nobody has committed, and the shell in front.
fn beside_a_shell(host: &Client) -> (App, String) {
    std::fs::write(host.0.join("Orbit/notes.txt"), "First\nSecond\nThird\n").unwrap();
    let login = agent(host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let mut app = window(host, 1280, 800);
    put(&mut app, host, &login);
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane-keys 1 ");
    (app, login)
}

/// The notes of a review, given to one that sleeps, wake it, and stand in its
/// prompt once it is awake: nothing of them is typed before. Where it does
/// not wake they are not taken for sent, and why is said.
#[test]
fn words_given_to_a_sleeper_wake_it_and_wait_for_its_prompt() {
    let host = computer();
    let (mut app, login) = beside_a_shell(&host);
    super::handing::note(&mut app, "Why this line?");
    std::fs::rename(host.0.join("codex"), host.0.join("away")).unwrap();
    app.click("notes-head send");
    bar_says(&mut app, &login, &format!("not-woken | It did not wake | {REMOVED}"));
    see(&mut app, "\nopening failed ");
    assert!(app.scene().lines().any(|line| line.starts_with("opening failed ") && line.ends_with(REMOVED)), "{}", app.scene());
    let has_them = |host: &Client| rows_of(host, &login).contains("Whythisline?");
    assert!(!has_them(&host));
    std::fs::rename(host.0.join("away"), host.0.join("codex")).unwrap();
    std::fs::write(host.0.join("r/play-wake"), "1200").unwrap();
    // They wait to be sent still.
    app.ask("review-changes");
    app.click("notes-head send");
    bar_says(&mut app, &login, "waking | Waking…");
    assert!(!has_them(&host));
    until(|| has_them(&host));
    until(|| !app.scene().contains("\nsleeping-"));
    app.ask("review-changes");
    see(&mut app, "\nchange-note 0 ");
    assert!(!app.scene().contains("\nnotes-head send "), "{}", app.scene());
}

/// A conversation as the computer tells it of an agent that sleeps in its
/// Terminal, played in a tab: what was said, and last of all `note`.
fn chat_of_a_sleeper(host: &Client, name: &str, note: &str) -> String {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let path = host.0.join(format!("{name}.jsonl"));
    let state = r#"{"follows":true,"can":["images","queue","steer"],"form":"chat","context":{"used":84000,"of":1000000},"options":[{"id":"model","name":"Model","value":"opus","shown":"Opus 5.5","locked":true,"choices":[{"id":"opus","name":"Opus 5.5"},{"id":"haiku","name":"Haiku 4.5"}]},{"id":"mode","name":"Mode","value":"default","shown":"Ask before edits","locked":true,"choices":[{"id":"default","name":"Ask before edits","access":"ask"},{"id":"acceptEdits","name":"Edit automatically","access":"edits"}]}]}"#;
    let said = r#"{"id":"i1","kind":"user","text":"Fix the login test","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-80000,"ms":72000,"end":"done"},{"id":"i5","kind":"text","turn":"i2","text":"Fixed the login test: the clock of the test ran **one hour** ahead."}"#;
    std::fs::write(&path, format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"state\":{state}}}\n{{\"after\":0,\"set\":[{said},{note}]}}\n")).unwrap();
    let opened = host.command(&["open", "--tab", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", path.to_str().unwrap()]).current_dir(folder).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    String::from_utf8(opened.stdout).unwrap().trim().to_owned()
}

const RESTS: &str = r#"{"id":"asleep","kind":"note","tone":"plain","of":"asleep","text":"Asleep. Your next message wakes it.","action":{"id":"wake","name":"Wake"},"actions":[{"id":"wake","name":"Wake"}]}"#;
const WAKES: &str = r#"{"id":"asleep","kind":"note","tone":"plain","of":"waking","text":"Waking Claude Code…"},{"id":"i9","kind":"user","text":"Now the one of the sign-up","files":[],"state":"waiting"}"#;
const FAILED: &str = r#"{"id":"asleep","kind":"note","tone":"bad","of":"asleep","text":"Claude Code did not wake: Its folder is no longer there.","action":{"id":"wake","name":"Try Again"},"actions":[{"id":"wake","name":"Try Again"},{"id":"terminal","name":"Show Terminal"}]}"#;
const ASKS: &str = r#"{"id":"asleep","kind":"note","tone":"plain","of":"asks","text":"Claude Code asks something in the Terminal.","action":{"id":"terminal","name":"Show Terminal"},"actions":[{"id":"terminal","name":"Show Terminal"}]}"#;

/// The chat of a sleeper is there to be read, not faded; its last line has
/// the moon and the button, and what it chose stays as it is: a press there
/// does not open its Terminal.
#[test]
fn the_chat_of_a_sleeper_says_so_in_its_last_line() {
    let host = computer();
    let ids = [("rests", RESTS), ("wakes", WAKES), ("failed", FAILED), ("asks", ASKS)].map(|(name, note)| chat_of_a_sleeper(&host, name, note));
    let mut app = window(&host, 1280, 800);
    let wanted = [
        ("Asleep. Your next message wakes it.", Some("asleep"), vec!["asleep/wake Wake"]),
        ("Waking Claude Code…", Some("waking"), vec![]),
        ("Claude Code did not wake: Its folder is no longer there.", Some("bad"), vec!["asleep/wake Try Again", "asleep/terminal Show Terminal"]),
        ("Claude Code asks something in the Terminal.", None, vec!["asleep/terminal Show Terminal"]),
    ];
    for (id, (words, sign, buttons)) in ids.iter().zip(wanted) {
        host.ok(&["focus", id]);
        see(&mut app, &format!("\ntalk-column {id} "));
        see(&mut app, "\ntalk-note asleep ");
        let scene = app.scene();
        assert_eq!(told(&scene, "talk-note asleep").as_deref(), Some(words), "{scene}");
        assert_eq!(told(&scene, "talk-note-sign asleep").as_deref(), sign, "{scene}");
        let shown: Vec<String> = scene.lines().filter_map(|line| line.strip_prefix("talk-note-button ")).map(|line| format!("{} {}", line.split(' ').next().unwrap(), line.splitn(6, ' ').nth(5).unwrap())).collect();
        assert_eq!(shown, buttons, "{scene}");
        assert!(!scene.contains("\nsleeping-"), "{scene}");
    }
    host.ok(&["focus", &ids[0]]);
    see(&mut app, &format!("\ntalk-column {} ", ids[0]));
    see(&mut app, "\ntalk-dock model ");
    app.click("talk-dock model");
    app.still();
    // One whose Terminal is to be shown says so at once.
    assert!(app.scene().contains("\ntalk-note asleep "), "{}", app.scene());
}

/// It is woken at its computer: while that is away its button is off.
#[test]
fn a_chat_does_not_wake_its_agent_while_the_computer_is_away() {
    let pair = Pair::new();
    let id = chat_of_a_sleeper(&pair.there, "rests", RESTS);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, &format!("\ntalk-column {id} "));
    see(&mut app, "\ntalk-note-button asleep/wake ");
    let button = |app: &mut App| told(&app.scene(), "talk-note-button asleep/wake");
    assert_eq!(button(&mut app).as_deref(), Some("Wake"));
    pause_bridge(&pair).disconnect();
    until(|| button(&mut app).as_deref() == Some("Wake off"));
    until(|| button(&mut app).as_deref() == Some("Wake"));
}

/// Makes the folder that `SLEEP_PICTURES` names ready for pictures: they are
/// made by hand, on a Mac as on Linux, to be looked at.
fn pictures() -> std::path::PathBuf {
    let folder = std::path::PathBuf::from(std::env::var_os("SLEEP_PICTURES").expect("SLEEP_PICTURES"));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn take(app: &mut App, folder: &std::path::Path, name: &str) {
    app.still();
    for theme in ["dark", "light"] {
        app.ask(&format!("appearance {theme}"));
        std::thread::sleep(std::time::Duration::from_millis(400));
        app.ask(&format!("theme {theme}"));
        std::thread::sleep(std::time::Duration::from_millis(250));
        app.ask(&format!("frame {}", folder.join(format!("{name}-{theme}.png")).display()));
        std::fs::write(folder.join(format!("{name}-{theme}.txt")), app.scene()).unwrap();
    }
}

#[test]
#[ignore]
fn pictures_of_agents_asleep() {
    let folder = pictures();
    let host = computer();
    let ids = side_by_side(&host);
    let mut app = window(&host, 1808, 1000);
    without_panel(&mut app);
    see(&mut app, &format!("\npane {} ", ids[0]));
    take(&mut app, &folder, "awake");
    for id in &ids {
        put(&mut app, &host, id);
    }
    until(|| toasts(&mut app).is_empty());
    take(&mut app, &folder, "asleep");
    (0..20).for_each(|_| drop(app.ask("bigger")));
    take(&mut app, &folder, "asleep-large");
    app.ask("actual-size");
    host.ok(&["focus", &ids[1]]);
    see(&mut app, &format!("\npane-keys {} ", ids[1]));
    std::fs::write(host.0.join("r/play-wake"), "8000").unwrap();
    for id in &ids {
        host.ok(&["focus", id]);
        see(&mut app, &format!("\npane-keys {id} "));
        send_key(&mut app, RETURN, 0);
    }
    take(&mut app, &folder, "waking");
}

#[test]
#[ignore]
fn pictures_of_what_puts_agents_to_sleep() {
    let folder = pictures();
    let host = computer();
    let login = agent(&host, "Atlas", "Fix the login", "Fixed the login test.", "");
    let server = agent(&host, "Orbit", "Try the server", "It listens.", r#"lost: {"kind":"typed"}"#);
    let works = state(&host, "Orbit", "working", "Reading the tests", "Write the guide");
    let new = state(&host, "Orbit", "idle", "", "Name the socket");
    let sort = agent(&host, "Orbit", "Sort the list", "It is sorted.", "");
    let mut app = window(&host, 1280, 860);
    host.ok(&["focus", &login]);
    see(&mut app, &format!("\npane-keys {login} "));
    for (id, name) in [(&login, "menu-row"), (&works, "menu-works"), (&new, "menu-new")] {
        app.menu_of(&format!("agent local.{id}"));
        take(&mut app, &folder, name);
        send_key(&mut app, ESCAPE, 0);
        until(|| !app.scene().contains("\nmenu shown "));
    }
    for (what, name) in [("computer local", "menu-computer"), ("workspace local.Orbit", "menu-project"), ("workspace local.Atlas", "menu-workspace")] {
        app.menu_of(what);
        take(&mut app, &folder, name);
        send_key(&mut app, ESCAPE, 0);
        until(|| !app.scene().contains("\nmenu shown "));
    }
    for (what, name) in [(format!("tab {login}"), "menu-tab"), (format!("pane {login}"), "menu-text")] {
        app.menu_of(&what);
        take(&mut app, &folder, name);
        send_key(&mut app, ESCAPE, 0);
        until(|| !app.scene().contains("\nmenu shown "));
    }
    for (at, id) in [&server, &sort].iter().enumerate() {
        super::list::press_with_command(&mut app, &format!("agent local.{id}"));
        // The row in front is chosen with the first.
        until(|| super::list::chosen(&mut app).as_deref() == Some(if at == 0 { "2" } else { "3" }));
    }
    app.click("button list-chosen-more");
    until(|| !app.menu().is_empty());
    take(&mut app, &folder, "menu-chosen");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nmenu shown "));
    send_key(&mut app, ESCAPE, 0);
    until(|| super::list::chosen(&mut app).is_none());
    app.menu_of(&format!("agent local.{server}"));
    app.choose("Put to Sleep");
    see(&mut app, "\nsleep card ");
    take(&mut app, &folder, "question");
    app.click("sleep cancel");
    app.ask("command 309");
    until(|| !toasts(&mut app).is_empty());
    take(&mut app, &folder, "toast");
    app.menu_of(&format!("pane {login}"));
    take(&mut app, &folder, "menu-asleep");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nmenu shown "));
    std::fs::write(host.0.join("r/play-sleep"), "9000").unwrap();
    app.menu_of(&format!("agent local.{sort}"));
    app.choose("Put to Sleep");
    until(|| toasts(&mut app).iter().any(|toast| toast.starts_with("Putting ")));
    take(&mut app, &folder, "putting");
    std::fs::rename(host.0.join("Atlas"), host.0.join("Away")).unwrap();
    app.click(&format!("sleeping-button {login}"));
    bar_says(&mut app, &login, &format!("not-woken | It did not wake | {GONE}"));
    take(&mut app, &folder, "not-woken");
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch ");
    app.ask("commit asleep");
    until(|| app.picks().iter().any(|pick| pick.contains("Fix the login")));
    take(&mut app, &folder, "search");
}

#[test]
#[ignore]
fn pictures_of_the_chat_of_a_sleeper() {
    let folder = pictures();
    let host = computer();
    let ids = [("rests", RESTS), ("wakes", WAKES), ("failed", FAILED), ("asks", ASKS)].map(|(name, note)| (name, chat_of_a_sleeper(&host, name, note)));
    let mut app = window(&host, 1100, 620);
    for (name, id) in &ids {
        host.ok(&["focus", id]);
        see(&mut app, &format!("\ntalk-column {id} "));
        see(&mut app, "\ntalk-note asleep ");
        take(&mut app, &folder, &format!("chat-{name}"));
    }
}
