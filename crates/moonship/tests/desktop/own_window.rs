//! A window of its own, for a project or a workspace, beside the main one:
//! what a program does once is the main one's to do, whichever of them is in
//! front, and each has what the others are told.
use super::*;
#[path = "own_window/beside.rs"]
mod beside;
#[path = "own_window/deleting.rs"]
mod deleting;
#[path = "own_window/life.rs"]
mod life;
#[path = "own_window/pages.rs"]
mod pages;
#[path = "own_window/pictures.rs"]
mod pictures;
#[path = "own_window/roads.rs"]
mod roads;
#[path = "own_window/seen.rs"]
mod seen;
#[path = "own_window/voice.rs"]
mod voice;
#[path = "own_window/walks.rs"]
mod walks;

/// An agent that comes to ask the person something at each line it gets, and
/// works on at the next.
const ASKS: &str = r"printf '\033]7501;state=working:app=test-agent\033\\'; while read x; do printf '\033]7501;state=blocked:kind=permission\033\\'; read x; printf '\033]7501;state=working\033\\'; done";
/// One that asks as soon as a file is there: several then ask together.
const ASKS_ONCE: &str = r#"printf '\033]7501;state=working:app=test-agent\033\\'; while [ ! -e "$HOME/now" ]; do sleep 0.01; done; printf '\033]7501;state=blocked:kind=permission\033\\'; read x"#;

/// An agent in a tab of its own in a folder: its Terminal.
fn agent(host: &Client, folder: &str, script: &str) -> String {
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let out = host.command(&["open", "--tab", "--", "sh", "-c", script]).current_dir(path).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// The project of a folder, as a window of its own is opened for it.
pub(super) fn project(host: &Client, folder: &str) -> String {
    format!("project {}", listed(host, folder, "root"))
}

/// What the computer tells of the workspace in a project's own folder.
pub(super) fn listed(host: &Client, folder: &str, what: &str) -> String {
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":"#).find(|row| row.contains(&format!(r#","project":"{folder}","#))).unwrap_or_else(|| panic!("no {folder}: {list}"));
    let told = if what == "id" { row } else { row.split(&format!(r#","{what}":"#)).nth(1).unwrap() };
    told.split('"').nth(1).unwrap().to_owned()
}

/// A window of its own for the workspace of this name.
pub(super) fn named(host: &Client, name: &str) -> String {
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":"#).find(|row| row.contains(&format!(r#","name":"{name}","#))).unwrap_or_else(|| panic!("no {name}: {list}"));
    format!("workspace {}", row.split('"').nth(1).unwrap())
}

/// Does something in one of the windows, by its number, and has the main one
/// at hand again.
pub(super) fn within<T>(app: &mut App, window: u32, act: impl FnOnce(&mut App) -> T) -> T {
    let before = std::mem::replace(&mut app.window, window);
    let done = act(app);
    app.window = before;
    done
}

/// The windows there are: what each holds and shows, without its title.
pub(super) fn windows(app: &mut App) -> Vec<String> {
    let told = app.ask("windows").replace("\\n", "\n");
    told.trim_start_matches("ok ").lines().filter_map(|line| line.split_once(" title ")).map(|(line, _)| line.to_owned()).collect()
}

/// Waits until a window has the keys, and shows this Terminal.
#[track_caller]
pub(super) fn comes_forward(app: &mut App, window: u32, shows: &str) {
    until(|| windows(app).iter().any(|line| line.starts_with(&format!("window {window} ")) && line.contains(" keys ") && line.ends_with(&format!(" shows {shows}"))));
}

pub(super) fn numbers(app: &mut App) -> Vec<u32> {
    windows(app).iter().map(|line| line.split(' ').nth(1).unwrap().parse().unwrap()).collect()
}

/// Opens a window of its own for a project or a workspace: its number, once
/// it has what the main one had of that.
#[track_caller]
pub(super) fn open(app: &mut App, holds: &str) -> u32 {
    let number = app.ask(&format!("open-window {holds}")).trim().trim_start_matches("ok ").parse().unwrap();
    within(app, number, |app| {
        app.ask("resize 1280 800");
        see(app, "\nprojects-ready");
    });
    until(|| windows(app).iter().any(|line| line.starts_with(&format!("window {number} ")) && !line.contains(" awaits ")));
    number
}

/// The tabs of pull requests that come back after a restart, a line each.
pub(super) fn kept_tabs(host: &Client) -> Vec<String> {
    let files = std::fs::read_dir(host.0.join("state/pull-tabs")).into_iter().flatten().flatten();
    files.flat_map(|file| std::fs::read_to_string(file.path()).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>()).collect()
}

/// The main window over one Terminal, which it shows.
pub(super) fn main_window(host: &Client, shows: &str) -> App {
    host.ok(&["focus", shows]);
    let mut app = App::notified(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, &format!("\npane {shows} "));
    see(&mut app, "\nprojects-ready");
    app
}

/// Has a window show one of its Terminals, asked of the computer: none
/// comes forward for it.
#[track_caller]
pub(super) fn show(host: &Client, app: &mut App, window: u32, terminal: &str) {
    host.ok(&["focus", terminal]);
    until(|| windows(app).iter().any(|line| line.starts_with(&format!("window {window} ")) && line.ends_with(&format!(" shows {terminal}"))));
}

/// Gives the keys to a window, or to another program, as the system does.
pub(super) fn keys_to(app: &mut App, to: Option<u32>) {
    for number in numbers(app) {
        if Some(number) != to {
            within(app, number, |app| app.ask("focus out"));
        }
    }
    if let Some(number) = to {
        within(app, number, |app| app.ask("focus in"));
    }
}

/// What the main window sounded and what it posted for the system to show,
/// each by its Terminals, a notification that sounds with a star.
fn rung(app: &mut App) -> (Vec<String>, Vec<String>) {
    let lines = |said: String| -> Vec<String> { said.trim_end().trim_start_matches("ok").trim_start().split("\\n").filter(|line| !line.is_empty()).map(str::to_owned).collect() };
    let sounds = lines(app.ask("alerts"));
    let sounds = sounds.iter().map(|line| line.split(' ').skip(1).take_while(|word| !word.starts_with('@')).collect::<Vec<_>>().join(" ")).collect();
    let posted = lines(app.ask("notifications"));
    let posted = posted.iter().map(|line| line.split('\t').collect::<Vec<_>>()).map(|line| format!("{}{}", line[1], if line[2] == "none" { "" } else { "*" })).collect();
    (sounds, posted)
}

/// How it rings when `ask` has agents ask, together: what sounds then and
/// what is posted, and nothing more after it. An Alert is due 150 ms after
/// the first agent asked: `comes` says whether one is to, which is waited for
/// however late a busy computer has it. Where none is, it is in vain.
pub(super) fn rings(app: &mut App, comes: bool, ask: impl FnOnce()) -> (Vec<String>, Vec<String>) {
    let before = rung(app);
    ask();
    let due = if comes { patience() } else { std::time::Instant::now() + std::time::Duration::from_millis(2500) };
    while rung(app) == before && std::time::Instant::now() < due {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    let (sounds, posted) = rung(app);
    (sounds[before.0.len()..].to_vec(), posted[before.1.len()..].to_vec())
}

fn status(host: &Client, agent: &str, wanted: &str) {
    until(|| host.ok(&["status"]).contains(&format!("{agent}\t{wanted}\t")));
}

/// How one agent rings that asks, which works on after it, and which the
/// window in front does not show where it `comes`.
fn ring_of(app: &mut App, host: &Client, agent: &str, comes: bool) -> (Vec<String>, Vec<String>) {
    let rang = rings(app, comes, || {
        host.ok(&["write", agent, "\r"]);
        status(host, agent, "blocked");
    });
    host.ok(&["write", agent, "\r"]);
    status(host, agent, "working");
    rang
}

/// How often a window woke so far: this question wakes it, too.
pub(super) fn woken(app: &mut App, window: u32) -> u64 {
    within(app, window, |app| app.ask("tended").trim().trim_start_matches("ok ").parse().unwrap())
}

/// The same once nothing but the question wakes it.
#[track_caller]
pub(super) fn quiet(app: &mut App, window: u32) -> u64 {
    let mut before = woken(app, window);
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(400));
        let now = woken(app, window);
        std::mem::replace(&mut before, now) + 1 == now
    });
    before
}

/// The same where time is short: a fifth of a second is enough. The main
/// window looks after its computers once a second, for ever, and asked in
/// steps that keep time with that it seems never to rest.
#[track_caller]
pub(super) fn rests(app: &mut App, window: u32) -> u64 {
    let (mut before, deadline) = (woken(app, window), patience());
    loop {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let now = woken(app, window);
        if std::mem::replace(&mut before, now) + 1 == now {
            return now;
        }
        assert!(std::time::Instant::now() < deadline, "window {window} never rests");
    }
}

/// It rings by what the window in front holds: a Terminal one sees there
/// nowhere, one that window has by its sound, and any other by the system's
/// notification. Once each time, and by the main window alone.
#[test]
fn an_agent_rings_once_and_as_the_window_in_front_has_it() {
    let host = Client::new();
    let [seen, hidden] = [(); 2].map(|()| agent(&host, "Orbit", ASKS));
    let (beside, nowhere) = (agent(&host, "Atlas", ASKS), agent(&host, "Nova", ASKS));
    let mut app = main_window(&host, &beside);
    app.ask("notify-auth granted");
    let own = open(&mut app, &project(&host, "Orbit"));
    show(&host, &mut app, own, &seen);
    assert!(windows(&mut app)[0].ends_with(&format!(" everything shows {beside}")), "{:?}", windows(&mut app));
    let nothing: (Vec<String>, Vec<String>) = Default::default();
    let sound = |agent: &str| (vec![agent.to_owned()], vec![]);
    let notice = |agent: &str| (vec![], vec![format!("{agent}*")]);

    // The window of its own has the keys: what the other one shows is not
    // seen there, though it may stand beside it.
    keys_to(&mut app, Some(own));
    assert_eq!(ring_of(&mut app, &host, &seen, false), nothing);
    assert_eq!(ring_of(&mut app, &host, &hidden, true), sound(&hidden));
    assert_eq!(ring_of(&mut app, &host, &beside, true), notice(&beside));
    assert_eq!(ring_of(&mut app, &host, &nowhere, true), notice(&nowhere));
    // The same with the main one out of sight.
    app.ask("visible off");
    assert_eq!(ring_of(&mut app, &host, &hidden, true), sound(&hidden));
    assert_eq!(ring_of(&mut app, &host, &nowhere, true), notice(&nowhere));
    app.ask("visible on");
    // Out of sight itself, as on a locked screen, it is no window in front.
    within(&mut app, own, |app| app.ask("visible off"));
    assert_eq!(ring_of(&mut app, &host, &seen, true), notice(&seen));
    within(&mut app, own, |app| app.ask("visible on"));

    // The main one has the keys: its list tells of every window's.
    keys_to(&mut app, Some(1));
    assert_eq!(ring_of(&mut app, &host, &beside, false), nothing);
    assert_eq!(ring_of(&mut app, &host, &seen, true), sound(&seen));
    assert_eq!(ring_of(&mut app, &host, &nowhere, true), sound(&nowhere));

    // Another program has them.
    keys_to(&mut app, None);
    assert_eq!(ring_of(&mut app, &host, &seen, true), notice(&seen));
    assert_eq!(ring_of(&mut app, &host, &beside, true), notice(&beside));

    // The other window rang none of it, and could not.
    within(&mut app, own, |app| {
        assert_eq!(rung(app), nothing);
        assert_eq!(app.ask("notify-auth").trim(), "ok unavailable");
    });
}

/// Agents that ask together ring once together, also where the window in
/// front has only some of them: those it has not are shown by the system,
/// and the sound is with them.
#[test]
fn agents_of_several_windows_that_ask_together_ring_once() {
    let host = Client::new();
    let seen = terminal_in(&host, "Orbit", "Shell");
    let (hidden, nowhere) = (agent(&host, "Orbit", ASKS_ONCE), agent(&host, "Nova", ASKS_ONCE));
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    app.ask("notify-auth granted");
    let own = open(&mut app, &project(&host, "Orbit"));
    show(&host, &mut app, own, &seen);
    keys_to(&mut app, Some(own));
    let rang = rings(&mut app, true, || std::fs::write(host.0.join("now"), "").unwrap());
    assert_eq!(rang, (vec![], vec![format!("{nowhere}*")]), "{hidden} is in the window in front");
}

/// What the bell's list gets, as news of a pull request, rings by the same
/// rule: once, and by the main window alone.
#[test]
fn news_rings_once_and_as_the_window_in_front_has_it() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "ring-checks = sound system\n").unwrap();
    let mut app = main_window(&host, &beside);
    app.ask("notify-auth granted");
    let own = open(&mut app, &project(&host, "Orbit"));
    show(&host, &mut app, own, &there);
    let [orbit, atlas] = ["Orbit", "Atlas"].map(|folder| listed(&host, folder, "id"));
    // How often it sounds, and how many are posted with a sound.
    let mut rang = |front: Option<u32>, workspace: &str, title: &str| {
        keys_to(&mut app, front);
        let (sounds, posted) = rings(&mut app, true, || drop(host.ok(&["list", "notify", "checks", title, "test failed", workspace, "0", "", title])));
        (sounds.len(), posted.iter().filter(|line| line.ends_with('*')).count())
    };
    assert_eq!(rang(Some(own), &orbit, "One"), (1, 0));
    assert_eq!(rang(Some(own), &atlas, "Two"), (0, 1));
    assert_eq!(rang(Some(1), &orbit, "Three"), (1, 0));
    assert_eq!(rang(None, &orbit, "Four"), (0, 1));
    assert_eq!(within(&mut app, own, rung), Default::default());
}

/// So do those of every connected computer, whatever the main window shows and
/// with one of its own for them or without: once each. A press on one leads to
/// the window that has it.
#[test]
fn news_ring_once_for_every_connected_computer() {
    let pair = Pair::new();
    let host = &pair.here;
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "ring-checks = sound system\n").unwrap();
    let beside = terminal_in(host, "Atlas", "Notes");
    let there = terminal_in(host, "Orbit", "Shell");
    for folder in ["Orbit", "Comet"] {
        terminal_in(&pair.there, folder, "Shell");
    }
    let mut app = main_window(host, &beside);
    app.ask("notify-auth granted");
    until(|| app.row("studio.Comet").is_some());
    // How often it sounds, and what is posted with a sound.
    let rang = |app: &mut App, front: Option<u32>, computer: &Client, title: &str| {
        keys_to(app, front);
        let orbit = listed(computer, "Orbit", "id");
        let (sounds, posted) = rings(app, true, || drop(computer.ok(&["list", "notify", "checks", title, "test failed", &orbit, "0", "", title])));
        (sounds.len(), posted.into_iter().filter_map(|line| line.strip_suffix('*').map(str::to_owned)).collect::<Vec<_>>())
    };
    assert_eq!(rang(&mut app, None, &pair.there, "Before").1.len(), 1);
    let own = open(&mut app, &project(host, "Orbit"));
    app.back_to("studio.Comet");
    see(&mut app, "active-computer studio ");
    let far = open(&mut app, &project(&pair.there, "Orbit"));
    app.back_to("local.Atlas");
    see(&mut app, "active-computer local ");
    assert_eq!(rings(&mut app, false, || ()), Default::default());

    assert_eq!(rang(&mut app, Some(far), &pair.there, "One"), (1, vec![]));
    assert_eq!(rang(&mut app, None, &pair.there, "Two").1.len(), 1);
    app.back_to("studio.Comet");
    see(&mut app, "active-computer studio ");
    assert_eq!(rang(&mut app, Some(far), &pair.there, "Three"), (1, vec![]));
    assert_eq!(rang(&mut app, Some(own), host, "Four"), (1, vec![]));
    let (sounds, posted) = rang(&mut app, None, host, "Five");
    assert_eq!((sounds, posted.len()), (0, 1), "{posted:?}");
    app.ask(&format!("notify-click {}", posted[0]));
    until(|| windows(&mut app).iter().any(|line| line.starts_with(&format!("window {own} ")) && line.ends_with(&format!(" keys shows {there}"))));
    assert!(windows(&mut app)[0].starts_with("window 1 studio everything shows"), "{:?}", windows(&mut app));
}

/// A question that was snoozed rings again as its time comes, also with the
/// main window at another computer than the window that has it.
#[test]
fn a_snoozed_question_rings_again_with_the_main_window_at_another_computer() {
    let pair = Pair::new();
    let host = &pair.here;
    let beside = terminal_in(host, "Atlas", "Notes");
    let asks = agent(host, "Orbit", ASKS);
    terminal_in(&pair.there, "Comet", "Shell");
    let mut app = main_window(host, &beside);
    app.ask("notify-auth granted");
    open(&mut app, &project(host, "Orbit"));
    until(|| app.row("studio.Comet").is_some());
    app.back_to("studio.Comet");
    see(&mut app, "active-computer studio ");
    keys_to(&mut app, Some(1));
    let ask = || {
        host.ok(&["write", &asks, "\r"]);
        status(host, &asks, "blocked");
    };
    assert_eq!(rings(&mut app, true, ask), (vec![asks.clone()], vec![]));
    host.ok(&["list", "snooze", &asks, "+4"]);
    until(|| rung(&mut app).0.len() > 1);
    assert_eq!(rings(&mut app, false, || ()), Default::default());
    assert_eq!(rung(&mut app), (vec![asks.clone(); 2], vec![]));
}

/// The same while the main window is at another computer: this one's agents
/// ring as the window of its own has them, whose list is of this computer
/// alone, and a press on what tells of one leaves the main window there.
#[test]
fn an_agent_rings_as_its_own_window_has_it_with_the_main_one_at_another_computer() {
    let pair = Pair::new();
    let host = &pair.here;
    let [seen, hidden] = [(); 2].map(|()| agent(host, "Orbit", ASKS));
    let nowhere = agent(host, "Nova", ASKS);
    list::two_workspaces(&pair.there);
    terminal_in(&pair.there, "Atlas", "Shell");
    let mut app = main_window(host, &nowhere);
    app.ask("notify-auth granted");
    let own = open(&mut app, &project(host, "Orbit"));
    show(host, &mut app, own, &seen);
    until(|| app.row("studio.Atlas").is_some());
    app.back_to("studio.Atlas");
    see(&mut app, "active-computer studio ");
    keys_to(&mut app, Some(own));
    assert_eq!(ring_of(&mut app, host, &seen, false), Default::default());
    assert_eq!(ring_of(&mut app, host, &hidden, true), (vec![hidden.clone()], vec![]));
    assert_eq!(ring_of(&mut app, host, &nowhere, true), (vec![], vec![format!("{nowhere}*")]));
    let list = within(&mut app, own, App::scene);
    assert!(list.contains("\nworkspace local.Orbit ") && !list.contains("studio"), "{list}");
    // One of the other computer has that one's alone, also as it is changed.
    let far = open(&mut app, &project(&pair.there, "Orbit"));
    within(&mut app, far, |app| {
        see(app, "\nworkspace studio.Draw ");
        app.menu_of("workspace studio.Draw");
        app.choose("Rename…");
        app.ask("commit Drawings");
        send_key(app, 0x24, 0);
        see(app, "\nworkspace studio.Drawings ");
        let list = app.scene();
        assert!(list.contains("\nworkspace studio.Orbit ") && !list.contains(" local"), "{list}");
    });

    keys_to(&mut app, None);
    host.ok(&["write", &hidden, "\r"]);
    until(|| rung(&mut app).1.contains(&format!("{hidden}*")));
    app.ask(&format!("notify-click {hidden}"));
    until(|| windows(&mut app)[1].ends_with(&format!(" keys shows {hidden}")));
    assert!(windows(&mut app)[0].starts_with("window 1 studio everything shows"), "{:?}", windows(&mut app));

    // It closes: what it had is the main window's to show, which comes back
    // from the other computer for it.
    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1, far]);
    host.ok(&["write", &hidden, "\r"]);
    status(host, &hidden, "working");
    let rang = rings(&mut app, true, || drop(host.ok(&["write", &hidden, "\r"])));
    assert_eq!(rang, (vec![], vec![format!("{hidden}*")]));
    app.ask(&format!("notify-click {hidden}"));
    until(|| windows(&mut app)[0] == format!("window 1 local everything shows {hidden}"));
}

/// The window a press on a notification leads to closes before it hears of
/// that. The main one has what it tells of by then, and shows it: on its
/// computer, where the main one was at another.
#[test]
fn a_press_on_a_notification_whose_window_closes_is_answered_by_the_main_one() {
    let pair = Pair::new();
    let host = &pair.here;
    let [asked, other] = [(); 2].map(|()| agent(host, "Orbit", ASKS));
    let there = terminal_in(&pair.there, "Atlas", "The same number");
    assert_eq!(there, asked);
    let mut app = main_window(host, &terminal_in(host, "Nova", "Notes"));
    app.ask("notify-auth granted");
    let own = open(&mut app, &project(host, "Orbit"));
    show(host, &mut app, own, &other);
    until(|| app.row("studio.Atlas").is_some());
    app.back_to("studio.Atlas");
    see(&mut app, "active-computer studio ");
    host.ok(&["write", &asked, "\r"]);
    until(|| rung(&mut app).1.contains(&format!("{asked}*")));
    app.at_once(&[format!("window {own} quit"), format!("notify-click {asked}")]);
    until(|| windows(&mut app) == [format!("window 1 local everything shows {asked}")]);
}

/// The Dock counts each agent that waits unseen once, whichever window has
/// it: the main window counts, also out of sight.
#[test]
fn the_dock_counts_each_agent_once() {
    let host = Client::new();
    let seen = terminal_in(&host, "Orbit", "Shell");
    let (hidden, nowhere) = (agent(&host, "Orbit", ASKS), agent(&host, "Nova", ASKS));
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    show(&host, &mut app, own, &seen);
    keys_to(&mut app, Some(own));
    app.ask("visible off");
    for (agent, count) in [(&hidden, "ok 1"), (&nowhere, "ok 2")] {
        host.ok(&["write", agent, "\r"]);
        until(|| app.ask("badge").trim() == count);
    }
    // The other window has heard of both by now.
    until(|| within(&mut app, own, |app| app.scene().contains(&format!("agent local.{hidden} "))));
    assert_eq!(within(&mut app, own, |app| app.ask("badge")).trim(), "ok");
    // Seen in its window, one waits no more: what is seen is the Core's.
    show(&host, &mut app, own, &hidden);
    until(|| app.ask("badge").trim() == "ok 1");
}

/// A press on a notification of the system leads to the window that has what
/// it tells of, which comes forward with the keys and makes room for it.
#[test]
fn a_press_on_a_notification_is_answered_by_the_window_that_has_it() {
    let host = Client::new();
    let seen = terminal_in(&host, "Orbit", "Shell");
    let (hidden, nowhere) = (agent(&host, "Orbit", ASKS), agent(&host, "Nova", ASKS));
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    app.ask("notify-auth granted");
    let own = open(&mut app, &project(&host, "Orbit"));
    show(&host, &mut app, own, &seen);
    for agent in [&hidden, &nowhere] {
        host.ok(&["write", agent, "\r"]);
        until(|| rung(&mut app).1.contains(&format!("{agent}*")));
    }
    let forwarded = |app: &mut App| [1, own].map(|window| within(app, window, |app| app.ask("forwarded").trim().to_owned()));
    within(&mut app, own, |app| {
        app.ask("go-to-terminal");
        see(app, "\nsearch everything ");
    });
    // The main window has the keys as it is pressed: they go over in the
    // middle of what it does.
    keys_to(&mut app, Some(1));
    app.ask(&format!("notify-click {hidden}"));
    until(|| windows(&mut app)[1].ends_with(&format!(" keys shows {hidden}")));
    assert!(windows(&mut app)[0].ends_with(&format!(" everything shows {beside}")), "{:?}", windows(&mut app));
    assert!(!within(&mut app, own, App::scene).contains("\nsearch everything "));
    assert_eq!(forwarded(&mut app), ["ok 0", "ok 1"]);
    // What no other window has is the main one's to show.
    app.ask(&format!("notify-click {nowhere}"));
    until(|| windows(&mut app)[0].ends_with(&format!(" shows {nowhere}")));
    assert!(windows(&mut app)[1].ends_with(&format!(" shows {hidden}")), "{:?}", windows(&mut app));
    assert_eq!(forwarded(&mut app), ["ok 1", "ok 1"]);
}

/// And so does one of a pull request, to its tab there.
#[test]
fn a_press_on_the_notification_of_a_pull_request_opens_it_in_the_window_that_has_its_workspace() {
    let host = Client::new();
    let (chat, mut app) = same_place::at_orbit_in(&host, same_place::TOLD, App::notified);
    let beside = terminal_in(&host, "Atlas", "Notes");
    show(&host, &mut app, 1, &beside);
    app.ask("notify-auth granted");
    let own = open(&mut app, &project(&host, "Orbit"));
    within(&mut app, own, |app| app.ask("page on"));
    keys_to(&mut app, None);
    same_place::news(&host, "Checks failed", &chat);
    until(|| app.ask("notifications").contains("Checks failed"));
    let token = app.ask("notifications").split('\t').nth(1).unwrap().to_owned();
    app.ask(&format!("notify-click {token}"));
    within(&mut app, own, same_place::in_its_tab);
    assert!(!app.scene().contains("\npr page ") && !app.scene().contains("\npull-tab "), "{}", app.scene());
    // Its tab comes back after a restart as those of the main window do.
    let kept = kept_tabs(&host);
    assert!(kept.len() == 1 && kept[0].contains(&listed(&host, "Orbit", "id")), "{kept:?}");
}

/// Each window follows its Core in what it holds, and what is chosen in one
/// moves no other.
#[test]
fn two_windows_follow_one_core_and_neither_moves_the_others_tab() {
    let host = Client::new();
    let [one, two] = ["One", "Two"].map(|title| terminal_in(&host, "Orbit", title));
    let beside = agent(&host, "Atlas", ASKS);
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    let shows = |app: &mut App, main: &str, there: &str| {
        let wanted = [main, there];
        until(|| windows(app).iter().zip(wanted).all(|(line, id)| line.ends_with(&format!(" shows {id}"))));
    };
    show(&host, &mut app, own, &one);
    shows(&mut app, &beside, &one);
    within(&mut app, own, |app| app.click(&format!("tab {two}")));
    shows(&mut app, &beside, &two);
    let nova = terminal_in(&host, "Nova", "New");
    host.ok(&["focus", &nova]);
    shows(&mut app, &nova, &two);
    app.click(&format!("agent local.{beside}"));
    shows(&mut app, &beside, &two);
    // What is typed goes to the Terminal of the window it is typed in.
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| app.ask("commit second"));
    app.ask("commit first");
    until(|| rows_of(&host, &two).contains("second") && rows_of(&host, &beside).contains("first"));
    assert!(!rows_of(&host, &two).contains("first") && !rows_of(&host, &beside).contains("second"));
}

/// A window of its own closes in the middle of what is done in it. Nothing
/// of it ends: the main one has it again, and it can be opened once more.
#[test]
fn closing_its_window_gives_everything_back_and_stops_nothing() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        see(app, &format!("\npane {there} "));
        app.ask("commit begun ");
    });
    until(|| rows_of(&host, &there).contains("begun"));
    // While it is there, the main one shows nothing of it, though its row is
    // in the list.
    host.ok(&["focus", &there]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(windows(&mut app)[0].ends_with(&format!(" shows {beside}")), "{:?}", windows(&mut app));
    assert!(app.row("local.Orbit").is_some_and(|row| !row.front));

    assert_eq!(within(&mut app, own, |app| app.ask("quit")).trim(), "ok");
    until(|| numbers(&mut app) == [1]);
    assert_eq!(app.answer(&format!("window {own} describe")), format!("error no window {own}"));
    // Its Terminal is the last the computer had in front, but in front
    // nowhere now: a program that asks for it brings it here.
    assert!(windows(&mut app)[0].ends_with(&format!(" shows {beside}")), "{:?}", windows(&mut app));
    keys_to(&mut app, Some(1));
    until(|| host.ok(&["layout"]).ends_with(&format!("focus {beside}\n")));
    host.ok(&["focus", &there]);
    see(&mut app, &format!("\npane {there} "));
    app.ask("commit goes on");
    until(|| rows_of(&host, &there).contains("begungoeson"));

    // Again: the main one shows another then.
    let again = open(&mut app, &project(&host, "Orbit"));
    assert_ne!(again, own);
    until(|| windows(&mut app)[1].ends_with(&format!(" shows {there}")));
    until(|| app.row("local.Orbit").is_some_and(|row| !row.front));
    assert!(!app.scene().contains(&format!("\npane {there} ")), "{}", app.scene());
    within(&mut app, again, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1]);
    assert!(rows_of(&host, &there).contains("begungoeson"));
}

/// What a program asks for right after somebody came to the main window comes
/// in front there and stays, however late that window's own word goes of what
/// it showed: its requests go one after the other, and those before it wait
/// for a busy computer.
#[test]
fn what_a_program_asks_for_as_one_comes_to_the_window_is_not_taken_back_by_what_that_showed() {
    for before in [0, 2] {
        let host = Client::new();
        let there = terminal_in(&host, "Orbit", "Shell");
        let beside = terminal_in(&host, "Atlas", "Notes");
        let mut app = main_window(&host, &beside);
        let own = open(&mut app, &project(&host, "Orbit"));
        keys_to(&mut app, Some(own));
        show(&host, &mut app, own, &there);
        within(&mut app, own, |app| app.ask("quit"));
        until(|| numbers(&mut app) == [1]);
        until(|| host.ok(&["layout"]).ends_with(&format!("focus {beside}\n")));
        let held = crate::pause_core(&host);
        for n in 0..before {
            app.ask(&format!("commit {n}"));
        }
        app.ask("focus in");
        let asked = host.command(&["focus", &there]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(held);
        assert!(asked.wait_with_output().unwrap().status.success());
        // What is typed after that word went is typed there.
        until(|| windows(&mut app)[0].ends_with(&format!(" shows {there}")));
        std::thread::sleep(std::time::Duration::from_millis(300));
        app.ask("commit goes on");
        until(|| rows_of(&host, &there).contains("goeson"));
        assert!(host.ok(&["layout"]).ends_with(&format!("focus {there}\n")), "{before}: {}", host.ok(&["layout"]));
    }
}

/// So it does where another program is in front as that window closes: what it
/// had in front comes in front in the main one as soon as it is asked for.
/// What waits unseen in the main one waits on, for nobody came there.
#[test]
fn what_a_window_that_closed_had_in_front_comes_in_front_while_nobody_is_at_the_main_one() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    let beside = agent(&host, "Atlas", ASKS);
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(own));
    show(&host, &mut app, own, &there);
    host.ok(&["write", &beside, "\r"]);
    let unseen = format!("\nunseen {beside}\n");
    until(|| host.ok(&["layout"]).contains(&unseen));

    keys_to(&mut app, None);
    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1]);
    assert!(windows(&mut app)[0].ends_with(&format!(" shows {beside}")), "{:?}", windows(&mut app));
    until(|| host.ok(&["layout"]).ends_with(&format!("focus {beside}\n")));
    assert!(host.ok(&["layout"]).contains(&unseen), "{}", host.ok(&["layout"]));
    host.ok(&["focus", &there]);
    until(|| windows(&mut app)[0].ends_with(&format!(" shows {there}")));
    // Somebody comes to what it shows, and to the agent after that.
    keys_to(&mut app, Some(1));
    assert!(host.ok(&["layout"]).contains(&unseen), "{}", host.ok(&["layout"]));
    app.click(&format!("agent local.{beside}"));
    until(|| !host.ok(&["layout"]).contains(&unseen));
}

/// What was begun in a window that closed wakes the one that has its
/// workspace since: here its project's, which nothing else wakes.
#[test]
fn a_job_of_a_window_that_closed_wakes_the_window_that_has_its_workspace_now() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    let shared = open(&mut app, &project(&host, "Orbit"));
    let own = open(&mut app, &format!("workspace {}", listed(&host, "Orbit", "id")));
    // Its project's window hears of it, and lets go of its Terminal.
    until(|| windows(&mut app)[1].ends_with(" shows"));
    assert!(!within(&mut app, shared, App::scene).contains("\npane "));
    let over = host.0.join("over");
    within(&mut app, own, |app| {
        app.ask(&format!("job {}", over.display()));
        app.ask("quit");
    });
    // And has it again as that window closes.
    until(|| windows(&mut app).get(1).is_some_and(|line| line.starts_with(&format!("window {shared} ")) && line.ends_with(&format!(" shows {there}"))));
    // It has something to tell again and again, far more often than anything
    // else wakes a window.
    let (before, mut asked) = (quiet(&mut app, shared), 0);
    std::fs::write(&over, "").unwrap();
    until(|| {
        asked += 1;
        woken(&mut app, shared) > before + asked + 50
    });
}

/// The main window looks after the computers, once a second, whichever
/// window is in front. Nothing wakes another one for it. And it asks the
/// system again whether Moonship may notify as any of them comes to the
/// front, back from where that is set perhaps.
#[test]
fn the_main_window_alone_looks_after_the_computers() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    app.ask("visible off");
    let asked = app.ask("notify-refreshed");
    keys_to(&mut app, Some(own));
    until(|| app.ask("notify-refreshed") != asked);
    // What shows in it may have it look at something once or twice, and more
    // often where that is slow to come. Were it woken for the computers too,
    // it would be so each time.
    let mut last = (0, 0);
    let alone = (0..5).any(|_| {
        let (there, here) = (quiet(&mut app, own), woken(&mut app, 1));
        std::thread::sleep(std::time::Duration::from_millis(3200));
        last = (woken(&mut app, own) - there, woken(&mut app, 1) - here);
        last.0 <= 3 && last.1 > 3
    });
    assert!(alone, "{last:?}");
}

/// What is saved in the settings' file is the same in every window, also in
/// one that opens later, with the keys its menus show. A line not understood
/// is told of once.
#[test]
fn settings_and_keys_are_the_same_in_every_window_and_told_of_once() {
    const SIZES: &str = "trap 'stty size' WINCH; while :; do sleep 0.05; done";
    let host = Client::new();
    let there = agent(&host, "Orbit", SIZES);
    let new = agent(&host, "Nova", SIZES);
    let beside = agent(&host, "Atlas", SIZES);
    host.ok(&["focus", &beside]);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    let log = host.0.join("app.log");
    let mut app = App::launch(host.command(&["app", "--control"]).stderr(std::fs::File::create(&log).unwrap()));
    app.ask("resize 1280 800");
    see(&mut app, &format!("\npane {beside} "));
    see(&mut app, "\nprojects-ready");
    let own = open(&mut app, &project(&host, "Orbit"));
    // How many rows of text fit into a Terminal, as its program hears it.
    let rows = |id: &str| -> u32 { host.ok(&["read", id]).lines().rfind(|line| !line.trim().is_empty()).and_then(|line| line.split(' ').next()?.parse().ok()).unwrap_or_default() };
    until(|| [&there, &beside].iter().all(|id| rows(id) > 30));
    let small = rows(&there);
    std::fs::write(host.0.join("config/settings"), "keybind = super+shift+j=new_tab\nfont-size = 26\nno-such-setting = 1\n").unwrap();
    let keys = |app: &mut App| app.ask("menus").contains("item New Tab\tcommand:\tj\t120000\t");
    let half = |id: &str| rows(id).abs_diff(small / 2) <= 1;
    until(|| keys(&mut app) && half(&beside));
    until(|| within(&mut app, own, keys) && half(&there));
    // The bar at the bottom is about more than one project.
    assert!(app.scene().contains("\nfoot bar ") && !within(&mut app, own, App::scene).contains("\nfoot bar "));
    let later = open(&mut app, &project(&host, "Nova"));
    assert!(within(&mut app, later, keys));
    until(|| half(&new));
    let told = std::fs::read_to_string(&log).unwrap();
    assert_eq!(told.lines().filter(|line| line.contains("no-such-setting")).count(), 1, "{told}");
}

/// Secure Keyboard Entry is on for the program: every window's menu says so,
/// and the one with the keys holds them.
#[test]
fn secure_keyboard_entry_is_one_for_every_window() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    terminal_in(&host, "Nova", "New");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    let says = |app: &mut App, window: u32| {
        within(app, window, |app| (app.ask("menu-checked secure-keyboard-entry").trim() == "ok true", app.ask("secure-keyboard").trim().trim_start_matches("ok ").to_owned()))
    };
    // Linux has no such item to tick.
    let ticked = cfg!(target_os = "macos");
    let (held, asked, off) = ((ticked, "asked true held true".to_owned()), (ticked, "asked true held false".to_owned()), (false, "asked false held false".to_owned()));
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| app.ask("command 42"));
    assert_eq!([says(&mut app, 1), says(&mut app, own)], [asked.clone(), held.clone()]);
    keys_to(&mut app, Some(1));
    assert_eq!([says(&mut app, 1), says(&mut app, own)], [held, asked.clone()]);
    #[cfg(target_os = "macos")]
    {
        let later = open(&mut app, &project(&host, "Nova"));
        assert_eq!(says(&mut app, later), asked);
        within(&mut app, later, |app| app.ask("quit"));
    }
    // Off again, in the other one.
    app.ask("command 42");
    assert_eq!([says(&mut app, 1), says(&mut app, own)], [off.clone(), off]);
}

/// The program under a chat hears that its Terminal has the keys, as one in a
/// Terminal does, in whichever window one writes to it: Claude Code goes by
/// that. Each window has its own way to the computer, and what they say on
/// the way from one to the other never comes in the wrong order.
#[test]
fn the_program_under_a_chat_has_the_keys_in_whichever_window_one_writes_to_it() {
    let host = Client::new();
    std::fs::write(host.0.join("hears-keys"), "").unwrap();
    let (id, say) = super::talking::typed_claude(&host);
    say("box", "boxed");
    let mut app = main_window(&host, &id);
    app.ask("focus in");
    super::talking::show_chat(&mut app, "\ntalk-composer ");
    let log = || std::fs::read_to_string(host.0.join("claude.log")).unwrap();
    let went = || log().lines().filter(|line| line.starts_with("message ")).count();
    let heard = || log().lines().filter(|line| line.starts_with("keys ") || line.starts_with("message ")).map(str::to_owned).collect::<Vec<_>>();
    let writes = |app: &mut App| {
        see(app, "\ntalk-composer ");
        let before = went();
        app.ask("commit Go on");
        send_key(app, 0x24, 0);
        until(|| went() > before);
        let heard = heard();
        assert_eq!(heard.iter().rfind(|line| line.starts_with("keys ")).unwrap(), "keys here", "{heard:?}");
    };
    writes(&mut app);
    // By the presses that open a window and close it again: more than once,
    // as it is a matter of moments.
    for _ in 0..4 {
        app.ask("command 345");
        until(|| windows(&mut app).iter().any(|line| !line.starts_with("window 1 ") && line.contains(" keys ") && line.ends_with(&format!(" shows {id}"))));
        let own = numbers(&mut app)[1];
        within(&mut app, own, |app| {
            app.ask("resize 1280 800");
            writes(app);
            app.ask("command 346");
        });
        until(|| numbers(&mut app) == [1]);
        writes(&mut app);
    }
    // Closed by its button, it leaves the keys to nobody.
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(own));
    until(|| heard().last().unwrap() == "keys here");
    within(&mut app, own, |app| app.ask("quit"));
    until(|| heard().last().unwrap() == "keys gone");
}

/// What a computer does not do for a window is said in that one, however busy
/// another is meanwhile.
#[test]
fn what_is_refused_is_said_in_the_window_that_asked_for_it() {
    let host = Client::new();
    list::two_workspaces(&host);
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    // No name can be kept: there is a folder where their file was.
    let names = host.0.join("state/restore.projects.names");
    std::fs::remove_file(&names).unwrap();
    std::fs::create_dir_all(names.join("mine")).unwrap();
    let says = "Cannot save Projects. Check your Moonship state folder";
    for name in ["a", "b", "c", "d", "e", "f"] {
        within(&mut app, own, |app| {
            app.menu_of("workspace local.Draw");
            app.choose("Rename…");
            app.ask(&format!("commit {name}"));
            send_key(app, 0x24, 0);
        });
        let busy = std::time::Instant::now() + std::time::Duration::from_millis(300);
        while std::time::Instant::now() < busy {
            app.at_once(&vec!["stats".into(); 20]);
        }
        assert!(!app.scene().contains(says), "{}", app.scene());
        within(&mut app, own, |app| {
            see(app, says);
            app.click("button notice");
            until(|| !app.scene().contains(says));
        });
    }
}

/// What the next start takes over is how the main window was left: what is
/// folded, what the list shows, and how wide it is. A window of its own is
/// as one likes, and keeps none of it; its list shows all it has.
#[test]
fn what_the_next_start_takes_over_is_the_main_windows() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    agent(&host, "Orbit", ASKS);
    let beside = terminal_in(&host, "Atlas", "Notes");
    let folded = |app: &mut App, name: &str| app.scene().lines().any(|line| line.starts_with(&format!("fold local.{name} ")) && line.contains(" folded "));
    let shows_all = |app: &mut App| app.scene().lines().any(|line| line.starts_with("button list-filter ") && line.contains(" all "));
    let left = |app: &mut App| {
        app.click("fold local.Orbit");
        until(|| folded(app, "Orbit"));
        let [x, y, ..] = rect_of(&app.scene(), "edge sidebar ");
        app.at_once(&[format!("mouse down 0 {} {}", x + 8, y + 400), format!("mouse drag 0 {} {}", x + 98, y + 400), format!("mouse up 0 {} {}", x + 98, y + 400)]);
    };
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    within(&mut app, own, |app| {
        left(app);
        assert_eq!(app.ask("defaults").trim(), "ok");
    });
    assert!(!folded(&mut app, "Orbit") && shows_all(&mut app));
    drop(app);
    let mut app = main_window(&host, &beside);
    until(|| app.scene().contains("\nfold local.Orbit "));
    assert!(!folded(&mut app, "Orbit") && shows_all(&mut app), "{}", app.scene());
    left(&mut app);
    assert!(app.menu_from("button list-filter").contains(&"Working".to_owned()));
    app.choose("Working");
    until(|| !shows_all(&mut app));
    assert!(app.ask("defaults").contains("SidebarWidth "));
    drop(app);
    let mut app = main_window(&host, &beside);
    until(|| app.scene().contains("\nfold local.Orbit "));
    assert!(folded(&mut app, "Orbit") && !shows_all(&mut app), "{}", app.scene());
}

/// One window looks for updates: the main one.
#[test]
fn one_window_of_an_installed_moonship_looks_for_updates() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    #[cfg(target_os = "macos")]
    let mut app = main_window(&host, &beside);
    #[cfg(target_os = "linux")]
    let mut app = {
        let folder = host.0.join("installed/moonship");
        std::fs::create_dir_all(folder.join("bin")).unwrap();
        std::fs::write(folder.join("VERSION"), version!()).unwrap();
        let (ours, there) = (env!("CARGO_BIN_EXE_moonship"), folder.join("bin/moonship"));
        std::fs::hard_link(ours, &there).or_else(|_| std::fs::copy(ours, &there).map(drop)).unwrap();
        let like = host.command(&["app", "--control"]);
        let mut command = Command::new(there);
        command.args(like.get_args());
        for (name, value) in like.get_envs() {
            if let Some(value) = value { command.env(name, value) } else { command.env_remove(name) };
        }
        host.ok(&["focus", &beside]);
        let mut app = App::launch(&mut command);
        app.ask("resize 1280 800");
        see(&mut app, "\nprojects-ready");
        app
    };
    let own = open(&mut app, &project(&host, "Orbit"));
    // What’s New offers to look, and opens in the window that can, whichever
    // it is asked for in.
    for window in [1, own] {
        within(&mut app, window, |app| app.ask("command 80"));
        see(&mut app, "\nnotes check ");
        send_key(&mut app, 0x35, 0);
        until(|| !app.scene().contains("\nnotes "));
    }
    assert!(!within(&mut app, own, App::scene).contains("\nnotes "));
}

/// A Core of before 0.29 in the place of a computer's: it does not know
/// which version it is, keeps no updates of agents, signs nobody in for a
/// window elsewhere, sets no agents up, and does not go now where it is
/// asked to make room.
/// What it is asked else, the one behind it answers. How often it was asked
/// the first.
pub(super) fn core_of_before(host: &Client) -> std::sync::Arc<AtomicUsize> {
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    // It has the lock too, as another Moonship would: the Keeper here leaves it
    // the place then, and has no socket of its own made there again.
    let (next, lock) = (host.0.join("r/next.lock"), host.0.join("r/core.lock"));
    let held = std::fs::File::create(&next).unwrap();
    held.lock().unwrap();
    std::fs::rename(next, lock).unwrap();
    let (socket, behind) = (host.0.join("r/core.sock"), host.0.join("r/was.sock"));
    std::fs::rename(&socket, &behind).unwrap();
    let listener = UnixListener::bind(&socket).unwrap();
    let asked = std::sync::Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    let framed = |words: &[u8]| [&u32::try_from(words.len()).unwrap().to_le_bytes()[..], words].concat();
    let refusal = move |why: &str| framed(&[&[4][..], &u32::try_from(why.len()).unwrap().to_le_bytes(), why.as_bytes()].concat());
    std::thread::spawn(move || {
        let _held = held;
        for mut window in listener.incoming().map_while(Result::ok) {
            let mut core = UnixStream::connect(&behind).unwrap();
            let (mut told, mut to) = (core.try_clone().unwrap(), window.try_clone().unwrap());
            // Whether its projects or its profiles are asked for here.
            let lists = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let listed = lists.clone();
            std::thread::spawn(move || {
                let mut some = vec![0; 1 << 16];
                'answers: while let Ok(n @ 1..) = told.read(&mut some) {
                    let mut answer = some[..n].to_vec();
                    while listed.load(Ordering::SeqCst) && answer.first_chunk().is_none_or(|length| answer.len() < 4 + u32::from_le_bytes(*length) as usize) {
                        let Ok(n @ 1..) = told.read(&mut some) else { break 'answers };
                        answer.extend_from_slice(&some[..n]);
                    }
                    if listed.load(Ordering::SeqCst) {
                        says_nothing_of_what_it_cannot(&mut answer);
                    }
                    if to.write_all(&answer).is_err() {
                        break;
                    }
                }
                let _ = to.shutdown(std::net::Shutdown::Both);
            });
            let count = count.clone();
            std::thread::spawn(move || {
                let mut length = [0; 4];
                while window.read_exact(&mut length).is_ok() {
                    let mut request = vec![0; u32::from_le_bytes(length) as usize];
                    let passed = window.read_exact(&mut request).and_then(|()| match request.first() {
                        // What is to be done about updates, or about setting
                        // up the agents.
                        Some(131 | 132) => window.write_all(&refusal("malformed request")),
                        // `sign-in` as the first word of what is asked of its profiles.
                        Some(62) if request.get(5..16) == Some(&b"\x07\0\0\0sign-in"[..]) => window.write_all(&refusal("moonship profiles [--json]")),
                        Some(69) => {
                            count.fetch_add(1, Ordering::Relaxed);
                            window.write_all(&refusal("malformed request"))
                        }
                        // To make room.
                        Some(5) => window.write_all(&refusal("not now")),
                        tag => {
                            if matches!(tag, Some(56 | 62)) {
                                lists.store(true, Ordering::SeqCst);
                            }
                            core.write_all(&framed(&request))
                        }
                    });
                    if passed.is_err() {
                        break;
                    }
                }
                let _ = core.shutdown(std::net::Shutdown::Both);
            });
        }
    });
    asked
}

/// The words that a Core keeps the updates of its agents and of Moonship,
/// signs them in and sets them up, in its projects and in its profiles, as
/// ones this version does not know.
fn says_nothing_of_what_it_cannot(answer: &mut [u8]) {
    for word in [&br#""agentUpdates":true"#[..], br#""profileSignIn":true"#, br#""moonshipUpdates":true"#] {
        if let Some(at) = answer.windows(word.len()).position(|bytes| bytes == word) {
            answer[at + word.len() - 4..at + word.len()].copy_from_slice(b"null");
        }
    }
    // How Moonship is set up in its agents, the last section of the projects.
    let mut end = answer.len();
    if let Some(at) = answer.windows(9).position(|bytes| bytes == br#"{"later":"#) {
        end = at - 8;
        answer[end] = 250;
    }
    // Those before it, with nothing in them.
    while end >= 8 && matches!(answer[end - 8..end], [5 | 6 | 10, 0, 0, 0, 0, 0, 0, 0]) {
        end -= 8;
        answer[end] = 250;
    }
}

/// A Core that an update left behind is asked once to make room for this
/// version, as the App starts: no other window asks it again.
#[test]
fn a_core_left_behind_by_an_update_is_asked_once_to_move_on() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", &beside]);
    let asked = core_of_before(&host);
    let log = host.0.join("app.log");
    let mut app = App::launch(host.command(&["app", "--control"]).stderr(std::fs::File::create(&log).unwrap()));
    app.ask("resize 1280 800");
    see(&mut app, "\nprojects-ready");
    let told = || std::fs::read_to_string(&log).unwrap().lines().filter(|line| line.ends_with(" stay on a Moonship before 0.29: not now")).count();
    until(|| told() == 1);
    let own = open(&mut app, &project(&host, "Orbit"));
    app.ask("visible off");
    keys_to(&mut app, Some(own));
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!((asked.load(Ordering::Relaxed), told()), (1, 1));
}

/// GitHub is asked for the list of pull requests by the main window, though
/// another one has the keys.
#[test]
fn github_is_asked_for_the_pull_requests_by_the_main_window() {
    let host = Client::new();
    let mut app = pull_page::pulls_of_orbit(&host);
    let gh = std::fs::read_to_string(host.0.join("gh")).unwrap();
    install_in(&host, "gh", &gh.replacen("#!/bin/sh\n", "#!/bin/sh\necho \"$@\" >> \"$HOME/asked\"\n", 1));
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(own));
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!host.0.join("asked").exists(), "{}", std::fs::read_to_string(host.0.join("asked")).unwrap());
}
