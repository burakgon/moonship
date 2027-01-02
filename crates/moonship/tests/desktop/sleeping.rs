//! Agents asleep in the window: the last screen in grey with its bar, what
//! puts them to sleep and wakes them, and what does not.
use super::closing::{press_offer, toasts};
use super::*;
use crate::made_up::{codex_conversation, now};

pub(super) const RETURN: u16 = 0x24;
pub(super) const ESCAPE: u16 = 0x35;
/// "Put to Sleep" and "Put Quiet Agents to Sleep" of the File menu.
pub(super) const SLEEP: &str = "command 309";
const QUIET: &str = "command 310";
/// What is said of one whose folder went, and of one whose program did.
pub(super) const GONE: &str = "Its folder is no longer there.";
const REMOVED: &str = "Codex is not installed any more.";
/// Where it is, which is where Moonship looks for it.
const PROGRAM: &str = ".local/bin/codex";

/// Codex as far as sleep goes: it tells by itself how its conversation goes
/// on (OSC 7577), says again what it said last there, has a prompt as Codex
/// draws it, and works at each line it is given, until one says that it is
/// done or has failed. Its conversation is a file of the title and those
/// words. Opened again it says nothing as long as `waits` is there, and it
/// holds as many megabytes as `heavy` says.
const CODEX: &str = r#"#!/bin/sh
encoded() { printf %s "$1" | base64 | tr -d '\n'; }
asks() { printf '› \033[2mAsk Codex to do anything\033[22m\033[3G'; }
echo "codex $* in ${PWD##*/}" >> "$HOME/started"
id=$CONVERSATION
while [ $# -gt 0 ]; do
    [ "$1" != resume ] || { id=$2; while [ -e "$HOME/waits" ]; do sleep 0.05; done; }
    shift
done
if [ -e "$HOME/heavy" ]; then
    perl -e 'my $held = "x" x ($ARGV[0] << 20); open my $told, ">", $ARGV[1]; close $told; sleep 1 while getppid() == $ARGV[2]' "$(cat "$HOME/heavy")" "$HOME/held-$$" $$ &
    until [ -e "$HOME/held-$$" ]; do sleep 0.05; done
fi
{ read -r title; read -r said; read -r more; } < "$HOME/conversations/$id"
printf '\033]0;%s\007' "$title"
report="pid=$$:time=$(date +%s):argv=$(encoded codex),$(encoded resume),$(encoded "$id")"
signed=$(printf '%s:%s' "$report" "$OSC7577_TOKEN" | (if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi) | cut -c1-64)
printf '\033]7577;%s:mac=%s\033\\\033[?2004h' "$report" "$signed"
for n in 1 2 3 4 5 6 7 8 9; do echo "$n $title: what it did there, as long as a line of a Terminal is wide and a little longer"; done
echo "$said"
[ -z "$more" ] || printf '%b\n' "$more"
printf '\033]7501;state=idle:app=codex:msg=%s\007' "$(encoded "$said")"
asks
while read -r line; do
    echo "heard <$line>"
    case $line in done) set -- done "All done." ;; fail) set -- error "API Error: 529" ;; *) set -- working "On it" ;; esac
    printf '\033]7501;state=%s:app=codex:msg=%s\007' "$1" "$(encoded "$2")"
    [ "$1" = working ] || asks
done
"#;
/// What its prompt says where nothing is typed.
const NOTHING_TYPED: &str = "› Ask Codex to do anything";

/// A computer with Codex, the stand-in, and one Terminal of a shell.
pub(super) fn computer() -> Client {
    let host = Client::new();
    furnish(&host);
    github_fixture(&host);
    host
}

pub(super) fn furnish(host: &Client) {
    install_in(host, PROGRAM, CODEX);
    std::fs::create_dir_all(host.0.join("conversations")).unwrap();
}

/// An agent in a tab of its own in a folder, that said something and waits
/// for no one. `more` is what it says after that, its lines parted by `\n`.
pub(super) fn agent(host: &Client, folder: &str, title: &str, said: &str, more: &str) -> String {
    goes_on(host, folder, &conversation(host, title, said, more))
}

/// A conversation of its own, by its name.
fn conversation(host: &Client, title: &str, said: &str, more: &str) -> String {
    let id = format!("0195f3a2-c4d6-7e8f-9a0b-{:012x}", std::fs::read_dir(host.0.join("conversations")).unwrap().count() + 1);
    std::fs::write(host.0.join("conversations").join(&id), format!("{title}\n{said}\n{more}\n")).unwrap();
    id
}

/// The same in a conversation of this name.
fn goes_on(host: &Client, folder: &str, id: &str) -> String {
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let opened = host.command(&["open", "--tab", "--", "codex"]).current_dir(path).env("CONVERSATION", id).env("PATH", path_with_codex(host)).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let terminal = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    until_written(host, &terminal, NOTHING_TYPED);
    terminal
}

fn path_with_codex(host: &Client) -> String {
    format!("{}:/usr/bin:/bin", host.0.join(".local/bin").display())
}

/// An agent that is opened again from here on says nothing, until it is let
/// go on.
pub(super) fn hold(host: &Client) {
    std::fs::write(host.0.join("waits"), "").unwrap();
}

pub(super) fn let_go_on(host: &Client) {
    std::fs::remove_file(host.0.join("waits")).unwrap();
}

/// Types words at an agent's prompt, once it has drawn that, and sends none of
/// them. One that wakes can sleep again before it has.
pub(super) fn type_there(host: &Client, id: &str, words: &str) {
    until(|| host.ok(&["read", id]).trim_end().lines().last().is_some_and(|row| row.starts_with(NOTHING_TYPED)));
    host.ok(&["write", id, words]);
    until_written(host, id, &format!("› {words}"));
}

/// Puts a menu away as another app that comes in front does: a key that the
/// seam gives goes on to the Terminal under it.
pub(super) fn put_away(app: &mut App) {
    app.ask("focus out");
    app.ask("focus in");
    until(|| !app.scene().contains("\nmenu shown "));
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
pub(super) fn bar_says(app: &mut App, id: &str, wanted: &str) {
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
pub(super) fn put(app: &mut App, host: &Client, id: &str) {
    host.ok(&["focus", id]);
    see(app, &format!("\npane-keys {id} "));
    app.ask(SLEEP);
    until(|| app.scene().contains(&format!("\nsleeping-bar {id} ")) || app.scene().contains(&format!("\nsleeping-fade {id} ")));
}

pub(super) fn window(host: &Client, wide: u32, high: u32) -> App {
    laid_out(App::start(host, &["app", "--control"]), wide, high)
}

fn laid_out(mut app: App, wide: u32, high: u32) -> App {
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
pub(super) fn side_by_side(host: &Client) -> [String; 5] {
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
pub(super) fn without_panel(app: &mut App) {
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

/// The notice of what was just put to sleep stands over its bar, whose Wake
/// can be pressed all the while.
#[test]
fn a_notice_does_not_lie_on_the_bar() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let mut app = window(&host, 1000, 700);
    put(&mut app, &host, &login);
    rest_on_notice(&mut app);
    let (notice, bar) = (app.place_of("toast 0"), app.place_of(&format!("sleeping-bar {login}")));
    assert!(notice[1] + notice[3] < bar[1], "{notice:?} {bar:?}");
    app.click(&format!("sleeping-button {login}"));
    until(|| !app.scene().contains("\nsleeping-") && toasts(&mut app).is_empty());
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
    // Its words can be found, where Return leads to the next, and chosen and
    // copied.
    app.ask("find");
    see(&mut app, "\nfind bar ");
    app.ask("commit login test");
    until(|| app.scene().lines().any(|line| line.starts_with("find bar ") && line.contains(" found ") && line.ends_with(" text login test")));
    send_key(&mut app, RETURN, 0);
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nfind bar "));
    dim(&mut app);
    app.ask("select-all");
    assert!(app.ask("copy").contains("Fixed the login test."));
    hold(&host);
    send_key(&mut app, RETURN, 0);
    bar_says(&mut app, &login, "waking | Waking…");
    assert!(!app.scene().contains(&format!("\nsleeping-button {login} ")), "{}", app.scene());
    agent_reads(&mut app, &format!("local.{login}"), "waking front now Fix the login | Waking…");
    send_key(&mut app, RETURN, 0);
    app.ask("commit leaked");
    // Words are answered for before the window has them. By the next answer it
    // has: let go on earlier, the agent could be awake first, on a slow Mac.
    app.scene();
    let_go_on(&host);
    until(|| !app.scene().contains("\nsleeping-"));
    assert!(!rows_of(&host, &login).contains("heard"), "{}", host.ok(&["read", &login]));
    until_written(&host, &login, NOTHING_TYPED);
    app.ask("commit go on");
    send_key(&mut app, RETURN, 0);
    until_written(&host, &login, "heard <go on>");
    let started = std::fs::read_to_string(host.0.join("started")).unwrap();
    assert_eq!(started.matches("codex resume ").count(), 1, "{started}");
    // Its button does as Return does, in whichever Pane it is.
    host.ok(&["join", &other, &login, "right"]);
    put(&mut app, &host, &other);
    host.ok(&["focus", &login]);
    see(&mut app, &format!("\npane-keys {login} "));
    app.click(&format!("sleeping-button {other}"));
    until(|| !app.scene().contains("\nsleeping-"));
    see(&mut app, &format!("\npane-keys {other} "));
}

/// Rests the pointer on the notice that says who sleeps, and offers to undo
/// that: it stays as long as the pointer does, or until that is no longer so.
fn rest_on_notice(app: &mut App) {
    until(|| !toasts(app).is_empty());
    let (x, y) = app.center_of("toast 0");
    app.ask(&format!("mouse move 0 {x} {y}"));
}

/// It says why it did not wake, and tries again. What said that it sleeps is
/// gone as soon as it wakes.
#[test]
fn one_that_did_not_wake_says_why_and_tries_again() {
    let host = computer();
    let login = agent(&host, "Atlas", "Fix the login", "Fixed the login test.", "");
    let mut app = window(&host, 1280, 800);
    put(&mut app, &host, &login);
    rest_on_notice(&mut app);
    std::fs::rename(host.0.join("Atlas"), host.0.join("Away")).unwrap();
    send_key(&mut app, RETURN, 0);
    until(|| toasts(&mut app).is_empty());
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
    put_away(app);
    [rows[at].clone(), rows.get(at + 1).cloned().unwrap_or_default()]
}

/// Waits until the menu of what is named so has this row. One that has just
/// come back can be put to sleep again once it told its conversation.
pub(super) fn until_offered(app: &mut App, what: &str, row: &str) {
    until(|| {
        app.menu_of(what);
        let there = menu_rows(app).iter().any(|offered| offered == row);
        put_away(app);
        there
    });
}

/// An agent that says it is in a state, with nothing behind it that could
/// be opened again.
pub(super) fn state(host: &Client, folder: &str, state: &str, word: &str, title: &str) -> String {
    agent_in(host, folder, &[(state, word, title)])
}

/// "Put to Sleep" stands right above what closes or puts away, in every menu
/// of an agent, and says why where it cannot be now: for a moment at its
/// right, and what lasts under it. A sleeper has "Wake" there. A shell has
/// neither.
#[test]
fn the_menu_offers_it_where_it_can_be_done_and_says_why_not() {
    let host = computer();
    std::fs::write(host.0.join("heavy"), "150").unwrap();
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
    put_away(&mut app);
    // Of a workspace it is above Archive, and for all its agents that can.
    assert_eq!(offered(&mut app, "workspace local.Orbit")[0], "Put to Sleep");
    // One press, and "Wake" stands in the same place.
    app.menu_of(&row(&login));
    app.choose("Put to Sleep");
    until(|| !toasts(&mut app).is_empty());
    let said = toasts(&mut app);
    let freed = said[0].strip_prefix("“Fix the login” is asleep. About ").and_then(|said| said.strip_suffix(" MB is free again. | Undo")).unwrap_or_else(|| panic!("{said:?}"));
    assert!((150..500).contains(&freed.parse().unwrap()), "{said:?}");
    until_offered(&mut app, &row(&login), "Wake");
    for what in [row(&login), format!("tab {login}"), format!("pane {login}")] {
        assert_eq!(offered(&mut app, &what), ["Wake", close], "{what}");
    }
    // Its Terminal takes nothing: there is no Paste.
    assert!(!app.menu_of(&format!("pane {login}")).contains(&"Paste".to_owned()));
    app.choose("Wake");
    until(|| !app.scene().contains("\nsleeping-"));
    until_offered(&mut app, &row(&login), "Put to Sleep");
}

/// Several go to sleep at one press and with no question: those that would
/// lose something stay awake, and the notice says how many. Its Undo wakes
/// the others.
#[test]
fn a_workspace_and_chosen_rows_sleep_at_one_press_and_undo_wakes_them() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let guide = agent(&host, "Orbit", "Write the guide", "Two parts are written.", "");
    let server = agent(&host, "Orbit", "Try the server", "It listens.", "");
    type_there(&host, &server, "half a");
    let atlas = agent(&host, "Atlas", "Sort the list", "It is sorted.", "");
    let mut app = window(&host, 1280, 860);
    let sleeping = |app: &mut App| [&login, &guide, &server, &atlas].map(|id| agent_row(app, &format!("local.{id}")).is_some_and(|row| row.starts_with("asleep ")));
    until(|| [&login, &guide, &server].iter().all(|id| agent_row(&mut app, &format!("local.{id}")).is_some()));
    app.menu_of("workspace local.Orbit");
    app.choose("Put to Sleep");
    until(|| toasts(&mut app) == ["2 agents are asleep. 1 stays awake, because something would be lost. | Undo"]);
    assert!(!app.scene().contains("\nsleep card "), "{}", app.scene());
    until(|| sleeping(&mut app) == [true, true, false, false]);
    press_offer(&mut app);
    until(|| sleeping(&mut app) == [false; 4]);
    for id in [&login, &guide] {
        until_offered(&mut app, &format!("agent local.{id}"), "Put to Sleep");
    }
    // What one says again it says after that, and only then it can be unread.
    until(|| agent_row(&mut app, &format!("local.{guide}")).is_some_and(|row| row.ends_with("| Two parts are written.")));
    // Rows chosen, one of another project among them.
    for (at, id) in [&guide, &atlas].iter().enumerate() {
        super::list::press_with_command(&mut app, &format!("agent local.{id}"));
        until(|| super::list::chosen(&mut app).as_deref() == Some(if at == 0 { "1" } else { "2" }));
    }
    app.click("button list-chosen-more");
    until(|| !app.menu().is_empty());
    assert_eq!(app.menu(), ["Mark 2 Rows as Unread", "Snooze 2 Rows…", "Mute Notifications", "Put 2 Rows to Sleep"]);
    app.choose("Put 2 Rows to Sleep");
    until(|| toasts(&mut app) == ["2 agents are asleep. | Undo"]);
    assert!(super::list::chosen(&mut app).is_none(), "{}", app.scene());
    until(|| sleeping(&mut app) == [false, true, false, true]);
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
    agent(&host, "Atlas", "Sort the list", "It is sorted.", "");
    let works = state(&host, "Orbit", "working", "Reading", "Name the socket");
    let mut app = window(&host, 1280, 860);
    host.ok(&["focus", &login]);
    see(&mut app, &format!("\npane-keys {login} "));
    until(|| app.row("local.Atlas").is_some());
    app.ask(QUIET);
    until(|| toasts(&mut app) == ["2 agents are asleep. | Undo"]);
    let state = |app: &mut App, id: &str| agent_row(app, &format!("local.{id}")).unwrap().split(' ').next().unwrap().to_owned();
    until(|| [&login, &guide, &works].map(|id| state(&mut app, id)) == ["quiet", "asleep", "working"] && app.row("local.Atlas").unwrap().state == "asleep");
    app.ask(QUIET);
    until(|| toasts(&mut app).iter().any(|toast| toast == "No quiet agent here can be put to sleep."));
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane-keys 1 ");
    app.ask(QUIET);
    until(|| state(&mut app, &login) == "asleep");
}

/// Nor does the one in front in another window, which somebody looks at too.
/// A window of its own has those of what it holds alone sleep.
#[test]
fn quiet_agents_sleep_but_those_in_front_in_a_window() {
    use super::own_window::{main_window, open, within};
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let guide = agent(&host, "Orbit", "Write the guide", "Two parts are written.", "");
    let list = agent(&host, "Atlas", "Sort the list", "It is sorted.", "");
    let plan = agent(&host, "Atlas", "Plan the week", "The week is planned.", "");
    let mut app = main_window(&host, &list);
    let own = open(&mut app, &super::along::workspace(&host, "Orbit"));
    within(&mut app, own, |app| {
        app.click(&format!("tab {login}"));
        see(app, &format!("\npane-keys {login} "));
    });
    let asleep = |app: &mut App| [&login, &guide, &list, &plan].map(|id| agent_row(app, &format!("local.{id}")).is_some_and(|row| row.starts_with("asleep ")));
    within(&mut app, own, |app| {
        until_offered(app, &format!("tab {guide}"), "Put to Sleep");
        app.ask(QUIET);
        until(|| toasts(app) == ["“Write the guide” is asleep. | Undo"]);
    });
    until(|| asleep(&mut app) == [false, true, false, false]);
    until_offered(&mut app, &format!("tab {plan}"), "Put to Sleep");
    app.ask(QUIET);
    until(|| toasts(&mut app) == ["“Plan the week” is asleep. | Undo"]);
    until(|| asleep(&mut app) == [false, true, false, true]);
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

/// Its tab closes unasked, as nothing runs there, and brought back it sleeps
/// on.
#[test]
fn a_sleeper_that_was_closed_comes_back_asleep() {
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let mut app = window(&host, 1280, 800);
    put(&mut app, &host, &login);
    until(|| toasts(&mut app).is_empty());
    app.ask("command 7");
    until(|| !toasts(&mut app).is_empty());
    assert!(!app.scene().contains(&format!("\ntab {login} ")), "{}", app.scene());
    press_offer(&mut app);
    see(&mut app, &format!("\npane-keys {login} "));
    bar_says(&mut app, &login, "asleep | Asleep | Press Return to wake it");
    agent_reads(&mut app, &format!("local.{login}"), "asleep front now Fix the login | Asleep · Fixed the login test.");
}

/// An agent as `agent` has it, typed to a shell, with these words more, after
/// a command was left running there.
pub(super) fn typed_after(host: &Client, folder: &str, command: &str, words: &str, title: &str, said: &str) -> String {
    let id = conversation(host, title, said, "");
    let path = host.0.join(folder);
    let shell = host.lab().join("shell/sh");
    let opened = host.command(&["open", "--tab", "--", shell.to_str().unwrap()]).current_dir(path).env("CONVERSATION", id).env("PATH", path_with_codex(host)).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let terminal = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    host.ok(&["write", &terminal, &format!("{command} & codex {words}\r")]);
    until_written(host, &terminal, NOTHING_TYPED);
    terminal
}

/// What one would lose is asked about first, and nothing beside it: Cancel
/// leaves it awake, and "Put to Sleep" puts it to sleep.
#[test]
fn one_that_would_lose_something_is_asked_about_first() {
    let host = computer();
    let server = typed_after(&host, "Orbit", "sleep 600", "--full-auto", "Try the server", "It listens.");
    let mut app = window(&host, 1280, 800);
    host.ok(&["focus", &server]);
    see(&mut app, &format!("\npane-keys {server} "));
    type_there(&host, &server, "half a");
    app.ask(SLEEP);
    see(&mut app, "\nsleep card ");
    let scene = app.scene();
    for words in ["Put “Try the server” to Sleep?", "What you typed in “Try the server” and did not send is lost.", "sleep is still running, and ends.", "It comes back without “--full-auto”, which it was started with."] {
        assert!(scene.contains(words), "no {words:?} in {scene}");
    }
    app.click("sleep cancel");
    until(|| !app.scene().contains("\nsleep card "));
    assert!(!app.scene().contains("\nsleeping-") && toasts(&mut app).is_empty(), "{}", app.scene());
    app.ask(SLEEP);
    see(&mut app, "\nsleep card ");
    app.click("sleep confirm");
    bar_says(&mut app, &server, "asleep | Asleep | Press Return to wake it");
}

/// On another computer one sleeps and wakes as here, by its row or in front,
/// and what it would lose is asked about first. While that computer is away
/// its own line stands there, over the same grey and with no bar, and Return
/// wakes nobody.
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
    assert_eq!(app.menu_of(&format!("agent {name}")).iter().rev().take(2).collect::<Vec<_>>(), ["Close", "Put to Sleep"]);
    app.choose("Put to Sleep");
    until(|| toasts(&mut app) == ["“Fix the login” is asleep. | Undo"]);
    agent_reads(&mut app, &name, "asleep back now Fix the login | Asleep · Fixed the login test.");
    see(&mut app, "active-computer local ");
    assert_eq!(app.menu_of(&format!("agent {name}")).iter().rev().take(2).collect::<Vec<_>>(), ["Close", "Wake"]);
    app.choose("Wake");
    until_offered(&mut app, &format!("agent {name}"), "Put to Sleep");
    type_there(&pair.there, &login, "half a");
    app.menu_of(&format!("agent {name}"));
    app.choose("Put to Sleep");
    see(&mut app, "\nsleep card ");
    assert!(app.scene().contains("What you typed in “Fix the login” and did not send is lost."), "{}", app.scene());
    app.click("sleep confirm");
    until(|| state(&mut app).as_deref() == Some("asleep"));
    app.menu_of(&format!("agent {name}"));
    app.choose("Wake");
    until(|| state(&mut app).as_deref() == Some("quiet"));
    // The menu of the computer has it for all of its quiet ones, above
    // Disconnect, and off while there is none.
    app.ask("computers");
    see(&mut app, "\ncomputers-row studio ");
    until_offered(&mut app, "computers-row studio", "Put Quiet Agents to Sleep");
    app.menu_of("computers-row studio");
    app.choose("Put Quiet Agents to Sleep");
    until(|| {
        app.menu_of("computers-row studio");
        let offered = menu_rows(&mut app);
        put_away(&mut app);
        offered.iter().any(|row| row == "off Put Quiet Agents to Sleep")
    });
    send_key(&mut app, ESCAPE, 0);
    until(|| state(&mut app).as_deref() == Some("asleep") && !app.scene().contains("\ncomputers card "));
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

/// Its list says that its agents can sleep, and what answers from there is
/// still the Moonship before its update: the window asks again as soon as the
/// link begins anew, and says nothing of it.
#[test]
fn a_computer_updated_while_it_is_connected_puts_an_agent_to_sleep_as_soon_as_its_link_begins_anew() {
    // It is asked before the link looks.
    let (pair, update) = Pair::before_an_update_seen_in("0.37", 3000);
    furnish(&pair.there);
    let id = agent(&pair.there, "Orbit", "Fix the login", "Fixed the login test.", "");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    let row = format!("agent studio.{id}");
    until(|| app.scene().contains(&row));
    until_offered(&mut app, &row, "Put to Sleep");
    app.menu_of(&row);
    update();
    app.choose("Put to Sleep");
    bar_says(&mut app, &id, "asleep | Asleep | Press Return to wake it");
    assert_eq!(toasts(&mut app), ["“Fix the login” is asleep. | Undo"]);
    send_key(&mut app, RETURN, 0);
    until(|| !app.scene().contains("\nsleeping-") && pair.there.ok(&["read", &id]).contains(NOTHING_TYPED));
}

/// Where the link does not begin anew by itself, as that computer does not say
/// which Moonship it has, the window says what is to be done.
#[test]
fn a_computer_updated_while_it_is_connected_says_to_reconnect_it_and_no_agent_there_ends() {
    let pair = Pair::through(&Pair::as_of("0.37")[0], "");
    furnish(&pair.there);
    let id = agent(&pair.there, "Orbit", "Fix the login", "Fixed the login test.", "");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    let row = format!("agent studio.{id}");
    until_offered(&mut app, &row, "Put to Sleep");
    app.menu_of(&row);
    app.choose("Put to Sleep");
    until(|| !toasts(&mut app).is_empty());
    assert_eq!(toasts(&mut app), ["Reconnect studio to do this. Moonship there was updated."]);
    assert!(pair.there.ok(&["read", &id]).contains(NOTHING_TYPED));
}

/// From a shell, for a computer that was connected: by the numbers it has.
#[test]
fn a_shell_puts_an_agent_of_another_computer_to_sleep_and_wakes_it() {
    let pair = Pair::new();
    furnish(&pair.there);
    let id = agent(&pair.there, "Orbit", "Fix the login", "Fixed the login test.", "");
    // All that are quiet are all but the one looked at there.
    pair.there.ok(&["focus", pair.there.ok(&["open", "--", "cat"]).trim()]);
    let asleep = || pair.there.ok(&["status"]).contains("asleep");
    let on = |args: &[&str]| pair.run(&[&["--on", "studio"], args].concat());
    assert!(on(&["sleep", &id]).starts_with(&format!("Terminal {id} is asleep.\n")));
    assert!(asleep());
    let refused = pair.here.run(&["--on", "studio", "write", &id, "hello\r"]);
    let why = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(!refused.status.success() && why.contains(&format!("Codex in Terminal {id} is asleep: moonship --on studio wake {id}.")), "{why}");
    assert_eq!(on(&["wake", &id]), "");
    until(|| !asleep() && pair.there.ok(&["read", &id]).contains(NOTHING_TYPED));
    until(|| on(&["sleep", "--quiet"]).starts_with(&format!("Terminal {id} is asleep.\n")));
    // There is none of this number, on either.
    let gone = pair.here.run(&["--on", "studio", "wake", "77"]);
    assert!(!gone.status.success() && String::from_utf8_lossy(&gone.stderr).contains("no terminal 77"), "{gone:?}");
    // One of before 0.40 knows neither.
    let earlier = Pair::earlier("0.37");
    for word in ["sleep", "wake"] {
        let said = earlier.here.run(&["--on", "studio", word, "1"]);
        assert!(!said.status.success() && String::from_utf8_lossy(&said.stderr).contains("The Moonship on that computer is older and puts no agent to sleep: update it, or reconnect it if you have."), "{said:?}");
    }
}

/// Asked to go on with a conversation that sleeps, its tab comes in front and
/// it wakes: nothing starts twice. Found in Search it is gone to, as any tab.
#[test]
fn a_conversation_to_resume_that_sleeps_is_gone_to_and_wakes() {
    let host = computer();
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    let id = codex_conversation(&host.0, folder.to_str().unwrap(), "Rename the socket", now(), 1);
    std::fs::write(host.0.join("conversations").join(&id), "Rename the socket\nIt has a name.\n\n").unwrap();
    let socket = goes_on(&host, "Orbit", &id);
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
    hold(&host);
    app.ask("command 83");
    until(|| app.picks().contains(&format!("*{row}")));
    send_key(&mut app, RETURN, 0);
    see(&mut app, &format!("\npane-keys {socket} "));
    bar_says(&mut app, &socket, "waking | Waking…");
    let_go_on(&host);
    until(|| !app.scene().contains("\nsleeping-"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

/// An agent that sleeps in the project's folder, with a file there that
/// nobody has committed, and the shell in front.
pub(super) fn beside_a_shell(host: &Client) -> (App, String) {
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
    std::fs::rename(host.0.join(PROGRAM), host.0.join("away")).unwrap();
    app.click("notes-head send");
    bar_says(&mut app, &login, &format!("not-woken | It did not wake | {REMOVED}"));
    see(&mut app, "\nopening failed ");
    assert!(app.scene().lines().any(|line| line.starts_with("opening failed ") && line.ends_with(REMOVED)), "{}", app.scene());
    let has_them = |host: &Client| rows_of(host, &login).contains("Whythisline?");
    assert!(!has_them(&host));
    std::fs::rename(host.0.join("away"), host.0.join(PROGRAM)).unwrap();
    hold(&host);
    // They wait to be sent still.
    app.ask("review-changes");
    app.click("notes-head send");
    bar_says(&mut app, &login, "waking | Waking…");
    assert!(!has_them(&host));
    let_go_on(&host);
    until(|| has_them(&host));
    until(|| !app.scene().contains("\nsleeping-"));
    app.ask("review-changes");
    see(&mut app, "\nchange-note 0 ");
    assert!(!app.scene().contains("\nnotes-head send "), "{}", app.scene());
}

/// A window whose notes of a review were sent to an agent that slept, which
/// `asks` something as it wakes; and the agent's Terminal.
pub(super) fn sent_to_one_that_asks(host: &Client, asks: &str) -> (App, String) {
    sent_in(host, asks, "120000")
}

/// The same in a window that waits this many ms for one to wake.
fn sent_in(host: &Client, asks: &str, wait: &str) -> (App, String) {
    std::fs::write(host.0.join("Orbit/notes.txt"), "First\nSecond\nThird\n").unwrap();
    let id = claude(host);
    let mut command = host.command(&["app", "--control"]);
    command.env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_WAKE_WAIT_MS", wait);
    let mut app = laid_out(App::launch(&mut command), 1280, 800);
    until_offered(&mut app, &format!("agent local.{id}"), "Put to Sleep");
    put(&mut app, host, &id);
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane-keys 1 ");
    super::handing::note(&mut app, "Why this line?");
    if !asks.is_empty() {
        std::fs::write(host.0.join("first-asks"), asks).unwrap();
    }
    app.click("notes-head send");
    until_written(host, &id, asks.lines().next().unwrap_or("direnv"));
    (app, id)
}

/// How Claude Code asks how to go on with a long conversation.
const RESUMES: &str = "❯ 1. Resume from summary (recommended)\n  2. Resume full session as-is";

/// Where the agent asks something as it wakes, the notes of a review do not
/// go into that question: it is answered in its Terminal, by the first keys
/// too, and they stand in its field then.
fn asks_first(asks: &str) {
    let host = computer();
    let (mut app, id) = sent_to_one_that_asks(&host, asks);
    // The box of before is no longer there to be taken for one that waits.
    assert!(!rows_of(&host, &id).contains("?forshortcuts"), "{}", rows_of(&host, &id));
    until(|| { let scene = app.scene(); scene.contains("\nopening written ") || scene.contains("\nopening asks ") });
    app.ask("key down 13 0 32 32 32");
    app.ask("key up 13 0 32 32 32");
    see(&mut app, "Answer the agent first. What you sent goes in then.");
    // Another window in front takes nothing of it away.
    app.ask("focus out");
    app.ask("focus in");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!host.0.join("asked").exists() && !rows_of(&host, &id).contains("Pastedtext"), "{}", rows_of(&host, &id));
    // What was typed there leaves it the question it is.
    see(&mut app, "\nopening asks ");
    app.ask("key down 24 0 0d 0d 0d");
    app.ask("key up 24 0 0d 0d 0d");
    until_written(&host, &id, "Pasted text #1");
    assert_eq!(std::fs::read_to_string(host.0.join("asked")).unwrap(), "2\n");
    // It stands there, and the answer is nowhere in it.
    assert!(rows_of(&host, &id).contains("❯[Pastedtext#1+7lines]─"), "{}", rows_of(&host, &id));
    app.ask("review-changes");
    see(&mut app, "\nchange-note 0 ");
    let scene = app.scene();
    assert!(!scene.contains("\nnotes-head send ") && !scene.contains("\nopening "), "{scene}");
}

#[test]
fn what_an_agent_asks_as_it_wakes_is_answered_before_the_words_that_woke_it() {
    asks_first(RESUMES);
}

#[test]
fn what_an_agent_tells_that_it_asks_is_answered_before_the_words_that_woke_it() {
    asks_first("Do you trust the files in this folder?");
}

/// What a person does while what they sent waits for the agent of Terminal
/// `id` to have its field.
#[track_caller]
fn meanwhile(app: &mut App, id: &str, what: &str) {
    let press = |app: &mut App, across: fn(&[i32]) -> [i32; 2]| {
        let scene = app.scene();
        let pane = scene.lines().find_map(|line| line.strip_prefix(&format!("pane {id} "))).unwrap_or_else(|| panic!("{scene}")).to_owned();
        let [x, y] = across(&pane.split(' ').take(4).map(|n| n.parse().unwrap()).collect::<Vec<_>>());
        app.at_once(&["down", "up"].map(|kind| format!("mouse {kind} 0 {x} {y} 1")));
    };
    match what {
        "another app" => {
            app.ask("focus out");
            app.ask("focus in");
        }
        // Command-Tab, Alt-Tab: the window hears the first of the two.
        "another app by its keys" => {
            app.ask(if cfg!(target_os = "macos") { "key flags 37 100108 - - -" } else { "key flags 3a 80120 - - -" });
            meanwhile(app, id, "another app");
        }
        "its Terminal" => press(app, |at| [at[0] + at[2] / 2, at[1] + at[3] / 3]),
        "the ground of the list" => press(app, |at| [at[0] / 2, at[1] + at[3] * 3 / 4]),
        "Find" => {
            app.ask("command 8");
            see(app, "\nfind ");
            app.ask("commit zebra");
        }
        "Settings" => {
            app.ask("command 1");
            see(app, "\nsetting card ");
            app.ask(&format!("key down {ESCAPE:x} 0 1b 1b 1b"));
            app.ask(&format!("key up {ESCAPE:x} 0 1b 1b 1b"));
            until(|| !app.scene().contains("\nsetting card "));
        }
        "another tab" => {
            app.click("tab 1");
            see(app, "\npane-keys 1 ");
        }
        what => panic!("{what}"),
    }
    app.still();
}

/// Sends the notes on the diff in front with a press on Send, or by its key.
fn send_notes(app: &mut App, by_key: bool) {
    if !by_key {
        return app.click("notes-head send");
    }
    let held = if cfg!(target_os = "macos") { "100000" } else { "40000" };
    for kind in ["down", "up"] {
        app.ask(&format!("key {kind} 24 {held} 0d 0d 0d"));
    }
}

/// What was sent to an agent that sleeps goes into its prompt once that is
/// there, whatever the person turns to while it wakes.
#[track_caller]
fn goes_in_all_the_same(cases: &[(&str, bool)]) {
    for &(what, by_key) in cases {
        let host = computer();
        let (mut app, login) = beside_a_shell(&host);
        super::handing::note(&mut app, "Why this line?");
        hold(&host);
        send_notes(&mut app, by_key);
        bar_says(&mut app, &login, "waking | Waking…");
        see(&mut app, "What you sent goes to the agent");
        meanwhile(&mut app, &login, what);
        let_go_on(&host);
        if what == "another tab" {
            // It has its prompt, and is not in front.
            until_written(&host, &login, NOTHING_TYPED);
            app.still();
            host.ok(&["focus", &login]);
        }
        let deadline = patience();
        while !rows_of(&host, &login).contains("Whythisline?") {
            assert!(std::time::Instant::now() < deadline, "{what}: {} {}", rows_of(&host, &login), app.scene());
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!rows_of(&host, &login).contains("zebra") && !app.scene().contains("\nopening "), "{what}: {}", app.scene());
    }
}

#[test]
fn what_was_sent_to_a_sleeper_goes_in_whatever_app_comes_in_front() {
    goes_in_all_the_same(&[("another app", false), ("another app by its keys", false), ("another app", true)]);
}

#[test]
fn what_was_sent_to_a_sleeper_goes_in_whatever_is_pressed() {
    goes_in_all_the_same(&[("its Terminal", false), ("the ground of the list", true), ("Find", false)]);
}

#[test]
fn what_was_sent_to_a_sleeper_goes_in_whatever_else_is_looked_at() {
    goes_in_all_the_same(&[("Settings", false), ("another tab", false)]);
}

/// Escape in its Terminal, a press on the line of it and its tab closed take
/// back what was sent to an agent that wakes, and say so.
#[test]
fn what_was_sent_to_a_sleeper_is_taken_back_by_the_person_alone_and_that_is_said() {
    for (before, how) in [("", "Escape"), ("its Terminal", "Escape"), ("another app", "the line"), ("the ground of the list", "the line"), ("", "its tab closed"), ("its Terminal", "its tab closed")] {
        let host = computer();
        let (mut app, login) = beside_a_shell(&host);
        super::handing::note(&mut app, "Why this line?");
        hold(&host);
        app.click("notes-head send");
        bar_says(&mut app, &login, "waking | Waking…");
        see(&mut app, "What you sent goes to the agent");
        if !before.is_empty() {
            meanwhile(&mut app, &login, before);
        }
        match how {
            "Escape" => {
                app.ask(&format!("key down {ESCAPE:x} 0 1b 1b 1b"));
                app.ask(&format!("key up {ESCAPE:x} 0 1b 1b 1b"));
            }
            "the line" => app.click("opening holding"),
            _ => {
                host.ok(&["close", &login]);
            }
        }
        until(|| toasts(&mut app).iter().any(|says| says == "Not sent. The notes still wait."));
        assert!(!app.scene().contains("\nopening "), "{before}, {how}: {}", app.scene());
        let_go_on(&host);
        if how != "its tab closed" {
            until_written(&host, &login, NOTHING_TYPED);
            std::thread::sleep(std::time::Duration::from_secs(1));
            assert!(rows_of(&host, &login).contains(&NOTHING_TYPED.replace(' ', "")), "{before}, {how}: {}", rows_of(&host, &login));
        }
        host.ok(&["focus", "1"]);
        see(&mut app, "\npane-keys 1 ");
        app.ask("review-changes");
        see(&mut app, "\nnotes-head send ");
    }
}

/// What stands nowhere else, as what a failed action printed, is on the
/// clipboard where it does not go in after all, and the window says so.
#[test]
fn what_was_sent_to_a_sleeper_and_does_not_go_in_is_on_the_clipboard() {
    for woken in [true, false] {
        let host = computer();
        let folder = host.0.join("Orbit");
        std::fs::write(folder.join("fail.sh"), "echo 'Tests  1 failed | 12 passed (13)'\nexit 3\n").unwrap();
        host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Test", "sh fail.sh"]);
        let (mut app, login) = beside_a_shell(&host);
        app.ask("command 210");
        see(&mut app, "\nfailure-bar ");
        if woken {
            hold(&host);
        } else {
            std::fs::rename(host.0.join(PROGRAM), host.0.join("away")).unwrap();
        }
        app.click("failure-button ask");
        if woken {
            bar_says(&mut app, &login, "waking | Waking…");
            meanwhile(&mut app, &login, "its Terminal");
            app.ask(&format!("key down {ESCAPE:x} 0 1b 1b 1b"));
            until(|| toasts(&mut app).iter().any(|says| says == "Not sent. What you sent is on the clipboard."));
        } else {
            let says = format!(" {REMOVED} What you sent is on the clipboard.");
            until(|| app.scene().lines().any(|line| line.starts_with("opening failed ") && line.ends_with(&says)));
        }
        let kept = app.ask("pasteboard");
        assert!(kept.contains("Tests  1 failed | 12 passed (13)"), "{kept}");
    }
}

/// The agent's question takes its answer whatever was done beside it, and what
/// was sent goes in after that.
#[test]
fn what_was_sent_goes_in_once_the_question_is_answered_whatever_was_done_beside_it() {
    for what in ["the ground of the list", "another app by its keys", "Settings"] {
        let host = computer();
        let (mut app, id) = sent_to_one_that_asks(&host, RESUMES);
        see(&mut app, "Answer the agent first. What you sent goes in then.");
        meanwhile(&mut app, &id, what);
        see(&mut app, "Answer the agent first. What you sent goes in then.");
        answered(&mut app, &host, &id);
    }
}

/// Nor does it matter how long the question stood there.
#[test]
fn the_question_of_a_woken_agent_takes_its_answer_however_long_it_stood() {
    stands_long("");
}

#[test]
fn the_question_of_a_woken_agent_takes_its_answer_however_long_ago_the_person_turned_away() {
    stands_long("its Terminal");
}

#[track_caller]
fn stands_long(before: &str) {
    let host = computer();
    let (mut app, id) = sent_in(&host, RESUMES, "10000");
    let since = std::time::Instant::now();
    see(&mut app, "Answer the agent first. What you sent goes in then.");
    if !before.is_empty() {
        meanwhile(&mut app, &id, before);
    }
    std::thread::sleep(std::time::Duration::from_secs(11).saturating_sub(since.elapsed()));
    see(&mut app, "\nopening asks ");
    answered(&mut app, &host, &id);
}

/// A question that nobody can tell for one gets the answer too once the time
/// is over, and it is said that the notes did not go in.
#[test]
fn what_a_woken_agent_asks_in_a_way_of_its_own_takes_the_answer_once_the_time_is_over() {
    let host = computer();
    let (mut app, _) = sent_in(&host, "Shall it go on?", "6000");
    until(|| toasts(&mut app).iter().any(|says| says == "Timed out · check terminal before retrying"));
    for code in ["13 0 32 32 32", "24 0 0d 0d 0d"] {
        app.ask(&format!("key down {code}"));
        app.ask(&format!("key up {code}"));
    }
    until(|| std::fs::read_to_string(host.0.join("asked")).is_ok_and(|asked| asked == "2\n"));
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane-keys 1 ");
    app.ask("review-changes");
    see(&mut app, "\nnotes-head send ");
}

/// Answers it with the second, and sees that the notes stand in its field.
#[track_caller]
fn answered(app: &mut App, host: &Client, id: &str) {
    for code in ["13 0 32 32 32", "24 0 0d 0d 0d"] {
        app.ask(&format!("key down {code}"));
        app.ask(&format!("key up {code}"));
    }
    until_written(host, id, "Pasted text #1");
    assert_eq!(std::fs::read_to_string(host.0.join("asked")).unwrap(), "2\n");
    until(|| !app.scene().contains("\nopening "));
}

/// A line that stands there before the agent draws its field, as one of its
/// shell's, is no question, and nobody is told to answer one.
#[test]
fn a_line_in_front_of_the_field_of_a_woken_agent_is_no_question() {
    let host = computer();
    std::fs::write(host.0.join("first-says"), "direnv: loading ~/Orbit/.envrc\n").unwrap();
    let (mut app, id) = sent_to_one_that_asks(&host, "");
    let mut said = Vec::new();
    let deadline = patience();
    while !rows_of(&host, &id).contains("Pastedtext") {
        assert!(std::time::Instant::now() < deadline, "{}", app.scene());
        said.extend(app.scene().lines().filter(|line| line.starts_with("opening ")).map(|line| line.splitn(7, ' ').last().unwrap().to_owned()));
        said.dedup();
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(!said.is_empty() && said.iter().all(|line| !line.contains("Answer the agent first")), "{said:?}");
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
const WAKES: &str = r#"{"id":"asleep","kind":"note","tone":"plain","of":"waking","text":"Waking Claude Code…"}"#;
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

/// Claude Code, the chats' stand-in, in a tab of its own, its box drawn,
/// which answered once there. Opened again it says nothing as long as `waits`
/// is there, stands for a while at what `first-says` says, and asks first what
/// `first-asks` does.
pub(super) fn claude(host: &Client) -> String {
    const AGAIN: &str = r#"
if (grep { $_ eq '--resume' } @ARGV) {
    select undef, undef, undef, 0.05 while -e "$ENV{HOME}/waits";
    if (open my $says, '<', "$ENV{HOME}/first-says") {
        print <$says>;
        select undef, undef, undef, 4;
    }
    if (open my $asks, '<', "$ENV{HOME}/first-asks") {
        print "\e[?2004h", <$asks>, "\n";
        my $answer = <STDIN>;
        open my $kept, '>', "$ENV{HOME}/asked" or die;
        print $kept $answer;
    }
}
"#;
    let program = include_str!("../chat/claude.pl").replacen("\nuse warnings;\n", &format!("\nuse warnings;\n{AGAIN}"), 1);
    install_in(host, ".local/bin/claude", &program);
    std::fs::write(host.0.join("boxed"), "").unwrap();
    let opened = host.command(&["open", "--tab", "--", "claude"]).current_dir(host.0.join("Orbit")).env("PATH", path_with_codex(host)).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let terminal = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    until_written(host, &terminal, "? for shortcuts");
    host.ok(&["write", &terminal, "begun in a terminal\r"]);
    until_written(host, &terminal, "answered");
    terminal
}

/// One that works and tells nobody, as an old Claude Code, is offered it as
/// one at rest: its screen is looked at then, and it is said that it works.
/// Its row does not look asleep meanwhile. Once it rests it sleeps at the
/// same press.
#[test]
fn one_that_works_and_tells_nobody_stays_awake_and_says_so() {
    let host = computer();
    let id = claude(&host);
    let mut app = window(&host, 1280, 800);
    let row = format!("local.{id}");
    let state = |app: &mut App| agent_row(app, &row).unwrap().split(' ').next().unwrap().to_owned();
    host.ok(&["write", &id, "works untold\r"]);
    until_written(&host, &id, "esc to interrupt");
    until_offered(&mut app, &format!("agent {row}"), "Put to Sleep");
    let awake = state(&mut app);
    app.menu_of(&format!("agent {row}"));
    app.choose("Put to Sleep");
    let deadline = patience();
    while toasts(&mut app) != ["It is working."] {
        let scene = app.scene();
        assert!(std::time::Instant::now() < deadline && state(&mut app) == awake && !scene.contains("\nsleeping-"), "{scene}");
    }
    assert_eq!(state(&mut app), awake);
    // With the others at once it is left alone.
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane-keys 1 ");
    app.ask(QUIET);
    until(|| toasts(&mut app).iter().any(|toast| toast == "No quiet agent here can be put to sleep."));
    assert_eq!(state(&mut app), awake);
    host.ok(&["write", &id, "rests untold\r"]);
    until_written(&host, &id, "? for shortcuts");
    put(&mut app, &host, &id);
    bar_says(&mut app, &id, "asleep | Asleep | Press Return to wake it");
}

/// Shows the agent of a Terminal as a chat.
pub(super) fn chat_of(app: &mut App, host: &Client, id: &str) {
    host.ok(&["focus", id]);
    see(app, &format!("\npane {id} "));
    super::talking::show_chat(app, "Terminal answer to: begun in a terminal");
}

/// The chat of one that sleeps in its Terminal can be opened, and says so in
/// its last line, whose button wakes it. Put to sleep with its chat in front
/// it has the moon in its row, and no bar. The next message wakes it, waits
/// there until it is awake, and is answered.
#[test]
fn a_message_in_its_chat_wakes_an_agent_and_waits_until_it_is_awake() {
    let host = computer();
    let id = claude(&host);
    let mut app = window(&host, 1280, 800);
    let row = format!("local.{id}");
    let state = |app: &mut App, wanted: &str| until(|| agent_row(app, &row).is_some_and(|row| row.starts_with(wanted)));
    let note = |app: &mut App| told(&app.scene(), "talk-note asleep");
    let says = |app: &mut App, words: &str| until(|| note(app).as_deref() == Some(words));
    let resumed = || std::fs::read_to_string(host.0.join("claude.log")).unwrap().lines().filter(|line| line.starts_with("argv --resume ")).count();
    until_offered(&mut app, &format!("agent {row}"), "Put to Sleep");
    put(&mut app, &host, &id);
    chat_of(&mut app, &host, &id);
    says(&mut app, "Asleep. Your next message wakes it.");
    assert!(!app.scene().contains("\nsleeping-"), "{}", app.scene());
    app.click("talk-note-button asleep/wake");
    until(|| note(&mut app).is_none());
    assert_eq!(resumed(), 1);
    until_offered(&mut app, &format!("agent {row}"), "Put to Sleep");
    app.ask(SLEEP);
    says(&mut app, "Asleep. Your next message wakes it.");
    state(&mut app, "asleep front ");
    rest_on_notice(&mut app);
    hold(&host);
    app.ask("commit go on");
    send_key(&mut app, RETURN, 0);
    says(&mut app, "Waking Claude Code…");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-waiting ") && line.ends_with(" go on")));
    state(&mut app, "waking front ");
    until(|| toasts(&mut app).is_empty());
    let_go_on(&host);
    see(&mut app, "Terminal answer to: go on");
    until(|| note(&mut app).is_none() && !app.scene().contains("\ntalk-waiting "));
    assert_eq!(resumed(), 2);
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
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| button(&mut app).as_deref() == Some("Wake off"));
    pair.run(&["bridge", "connect", "studio"]);
    until(|| button(&mut app).as_deref() == Some("Wake"));
}
