//! The background program, the Keeper, ends under an open window, and every
//! program in the Terminals with it (ADR-0061): the tabs, the chats and what
//! was written there come back, and the window says once what happened.
use super::talking::{composer, open, press, written};
use super::*;
use std::time::{Duration, Instant};

/// The card that says what happened.
const CARD: &str = "\nended card ";
/// What the window said while the Keeper lived and was out of reach, and
/// must never say of one that ended.
const UNTRUE: &str = "keep running";

pub(super) fn keeper(host: &Client) -> Option<String> {
    std::fs::read_to_string(host.0.join("r/keeper.pid")).ok().map(|pid| pid.trim().to_owned())
}

fn runs(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().unwrap().success()
}

/// Kills the Keeper as the system does where the memory runs out.
#[track_caller]
pub(super) fn kill_keeper(host: &Client) -> String {
    let pid = keeper(host).expect("a Keeper runs");
    assert!(Command::new("kill").args(["-KILL", &pid]).status().unwrap().success());
    pid
}

/// Ends the Keeper and all it began, as the computer does as it goes down,
/// and empties what a start of it empties.
#[track_caller]
pub(super) fn goes_down(host: &Client) {
    let keeper = keeper(host).expect("a Keeper runs");
    let its = Command::new("pgrep").args(["-P", &keeper]).output().unwrap();
    let all: Vec<String> = String::from_utf8(its.stdout).unwrap().split_whitespace().map(str::to_owned).chain([keeper]).collect();
    let _ = Command::new("kill").arg("-TERM").args(&all).status();
    until(|| !all.iter().any(|pid| runs(pid)));
    std::fs::remove_dir_all(host.0.join("r")).unwrap();
}

/// Looks at the window until `done` of what it shows, as long as a busy
/// computer may take, and gives everything it showed on the way.
#[track_caller]
fn watch(app: &mut App, what: &str, mut done: impl FnMut(&str) -> bool) -> Vec<String> {
    let (began, mut seen) = (Instant::now(), Vec::new());
    loop {
        let scene = app.scene();
        let there = done(&scene);
        seen.push(scene);
        if there {
            return seen;
        }
        assert!(began.elapsed() < Duration::from_secs(60), "waited {:.1?} for {what}: {}", began.elapsed(), seen.last().unwrap());
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// What the card says, line by line.
fn said(scene: &str) -> Vec<&str> {
    scene.lines().filter_map(|line| line.strip_prefix("ended-says Plain ")).collect()
}

/// The tabs of the strip by the words on them, once each: the panes of one
/// tab all tell of it.
pub(super) fn names(scene: &str) -> Vec<String> {
    let mut names: Vec<String> = scene.lines().filter(|line| line.starts_with("tab ")).filter_map(|line| line.splitn(8, ' ').nth(7)).map(str::to_owned).collect();
    names.dedup();
    names
}

/// The Core's split of a tab in two, whatever the numbers of its Terminals.
fn split(host: &Client) -> bool {
    host.ok(&["layout"]).lines().any(|line| line.starts_with("split row("))
}

#[test]
fn a_killed_keeper_gives_way_to_another_with_the_tabs_the_chat_and_its_draft_and_it_is_said_once() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display())).unwrap();
    let server = terminal_in(&host, "Orbit", "Server");
    let logs = terminal_in(&host, "Orbit", "Logs");
    host.ok(&["join", &logs, &server, "right"]);
    let chat = host.command(&["open", "--tab", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--agent", "claude"]).current_dir(host.0.join("Orbit")).output().unwrap();
    let chat = String::from_utf8(chat.stdout).unwrap().trim().to_owned();
    host.ok(&["focus", &chat]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit before the end");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "You said: before the end");
    app.ask("commit half a thought");
    assert_eq!(composer(&mut app), "half a thought");
    let before = names(&app.scene());
    assert!(before.len() == 2 && split(&host), "{before:?}");

    let killed = kill_keeper(&host);
    let seen = watch(&mut app, "the card that says what happened", |scene| scene.contains(CARD));
    assert!(seen.iter().all(|scene| !scene.contains(UNTRUE)), "{}", seen.iter().find(|scene| scene.contains(UNTRUE)).unwrap());
    let last = seen.last().unwrap();
    assert!(last.contains("Moonship’s background program ended"), "{last}");
    assert_eq!(
        said(last),
        [
            "Every program in the Terminals ended with it, and the text in them is gone.",
            "Your tabs and chats are back, with what you had written there and not sent. Agents are back in their conversations where they can be.",
        ]
    );
    let now = keeper(&host).unwrap();
    assert!(now != killed && runs(&now) && !runs(&killed));
    // The chat names its tab once it runs.
    watch(&mut app, "the tabs as they were", |scene| names(scene) == before);
    assert!(split(&host), "{}", host.ok(&["layout"]));

    // Return typed by habit leaves it there; its answer puts it away.
    press(&mut app, 0x24, 0, ["\r"; 3]);
    assert!(app.scene().contains(CARD));
    app.click("ended ok");
    watch(&mut app, "the chat with its draft", |scene| scene.contains("You said: before the end") && written(scene).as_deref() == Some("half a thought"));
    // And it is said once.
    std::thread::sleep(Duration::from_secs(3));
    let scene = app.scene();
    assert!(!scene.contains(CARD) && !scene.contains("\nlink "), "{scene}");

    // The chat goes on where it was.
    app.ask("focus in");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    watch(&mut app, "an answer in the chat that came back", |scene| scene.contains("You said: half a thought"));
}

#[test]
fn a_keeper_that_is_shut_down_under_a_window_is_begun_again_at_a_press_and_not_before() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Server");
    let mut app = open(&host);
    see(&mut app, "\npane 1 ");
    host.ok(&["shutdown"]);
    let seen = watch(&mut app, "the word that it has ended", |scene| scene.contains("\nbutton begin "));
    assert!(seen.iter().all(|scene| !scene.contains(UNTRUE)));
    assert!(seen.last().unwrap().contains("Moonship’s background program has ended\n"), "{}", seen.last().unwrap());
    // Whoever ended it wanted that.
    std::thread::sleep(Duration::from_secs(4));
    assert!(keeper(&host).is_none());
    assert!(app.scene().contains("\nbutton begin "));
    // In a narrow window its words go on to a second line, whole, with the
    // button beside them.
    let word = |scene: &str| -> Option<Vec<i32>> {
        let line = scene.lines().find_map(|line| line.strip_prefix("link "))?;
        Some(line.split(' ').take(4).map(|n| n.parse().unwrap()).collect())
    };
    let one = word(&app.scene()).unwrap();
    app.ask("resize 620 700");
    let two = watch(&mut app, "the word on two lines", |scene| word(scene).is_some_and(|now| now[3] > one[3]));
    let (card, button) = (word(two.last().unwrap()).unwrap(), app.place_of("button begin"));
    assert!(card[2] < one[2] && card[3] < 2 * one[3], "{one:?} {card:?}");
    assert!(button[1] >= card[1] && button[1] + button[3] <= card[1] + card[3] && button[0] + button[2] <= card[0] + card[2], "{card:?} {button:?}");
    app.click("button begin");
    watch(&mut app, "the tab that was open", |scene| scene.contains("\npane 1 ") && !scene.contains("\nlink ") && names(scene) == ["Server"]);
    // They know what they did.
    std::thread::sleep(Duration::from_secs(1));
    assert!(!app.scene().contains(CARD));
}

#[test]
fn a_keeper_killed_twice_in_a_minute_is_not_begun_over_and_over() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Server");
    let mut app = open(&host);
    see(&mut app, "\npane 1 ");
    kill_keeper(&host);
    watch(&mut app, "the card that says what happened", |scene| scene.contains(CARD));
    app.click("ended ok");
    let killed = kill_keeper(&host);
    watch(&mut app, "the word that it has ended", |scene| scene.contains("\nbutton begin "));
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(keeper(&host).as_deref(), Some(killed.as_str()), "another was begun");
    app.click("button begin");
    watch(&mut app, "the card once more", |scene| scene.contains(CARD) && names(scene) == ["Server"]);
}

/// It may end as the App opens, before that has its first list. The window took
/// itself for being at the next one then, as it had lost nothing, and stood there
/// without a tab, a word and a button for as long as it was open.
#[test]
fn a_keeper_that_ends_as_the_app_opens_is_followed_by_another_with_the_tabs() {
    for killed in [true, false] {
        let host = Client::new();
        terminal_in(&host, "Orbit", "Server");
        let first = super::computers::List(host.0.join("first.held"));
        std::fs::write(&first.0, []).unwrap();
        let mut app = App::launch(host.command(&["app", "--control"]).env("MOONSHIP_TEST_LIST_GATE", &first.0));
        app.ask("resize 1280 800");
        until(|| first.0.with_extension("waits").exists());
        if killed {
            kill_keeper(&host);
        } else {
            host.ok(&["shutdown"]);
        }
        first.release();
        if !killed {
            watch(&mut app, "the word that it has ended", |scene| scene.contains("\nbutton begin "));
            app.click("button begin");
        }
        watch(&mut app, "its tab", |scene| names(scene) == ["Server"] && scene.contains("\npane 1 "));
    }
}

/// By then a phone that comes back, or a command, may have begun another. It was
/// not asked for the tabs before the minute was over: who went to this computer
/// from another one saw its projects without a tab, and not a word about it.
#[test]
fn a_keeper_that_something_else_begins_within_that_minute_has_the_tabs_at_once() {
    for behind in [false, true] {
        let pair = Pair::new();
        let mut app = super::computers::both(&pair);
        kill_keeper(&pair.here);
        watch(&mut app, "the card that says what happened", |scene| scene.contains(CARD));
        app.click("ended ok");
        let second = kill_keeper(&pair.here);
        watch(&mut app, "the word that it has ended", |scene| scene.contains("\nbutton begin "));
        if behind {
            app.back_to("studio.Atlas");
            see(&mut app, "active-computer studio ");
        }
        until(|| !runs(&second));
        let since = Instant::now();
        begun_by_a_command(&pair.here);
        watch(&mut app, "the card once more", |scene| scene.contains(CARD));
        assert!(since.elapsed() < Duration::from_secs(30), "behind {behind}: after {:?}", since.elapsed());
        until(|| tabs(&pair.here) == 2);
    }
}

/// Begins one as a phone that comes back does, or any command: no tab is asked
/// for. The Core of the one before takes its line for a moment still, and answers
/// nothing.
fn begun_by_a_command(host: &Client) {
    until(|| host.run(&["layout"]).status.success());
}

/// How many tabs its Core has.
pub(super) fn tabs(host: &Client) -> usize {
    host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count()
}

/// The window with one tab, whose Keeper was killed, and the next one with that
/// tab, which the window is not at yet: its look at the computers is held back.
fn on_the_way_over(host: &Client) -> (App, super::computers::List) {
    terminal_in(host, "Orbit", "Server");
    let list = super::computers::List(host.0.join("list.held"));
    let mut app = App::launch(host.command(&["app", "--control"]).env("MOONSHIP_TEST_COMPUTERS_GATE", &list.0));
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    list.hold();
    let first = kill_keeper(host);
    until(|| keeper(host).is_some_and(|next| next != first && runs(&next)) && host.ok(&["layout"]) == "tab 1\n");
    (app, list)
}

/// Where the memory runs out, the next one may be ended as well, before the
/// window is at it. Nobody began a third: the window said that it brings the
/// tabs back until somebody pressed Try Again.
#[test]
fn a_keeper_that_ends_before_the_window_is_at_it_is_followed_by_another() {
    let host = Client::new();
    let (mut app, list) = on_the_way_over(&host);
    let second = kill_keeper(&host);
    until(|| !runs(&second));
    list.release();
    // What was open stands there until the window is at the third.
    let seen = watch(&mut app, "the card that says what happened", |scene| scene.contains(CARD) && names(scene) == ["Server"]);
    assert!(keeper(&host).is_some_and(|now| now != second && runs(&now)));
    assert!(seen.iter().all(|scene| !scene.contains("does not answer")), "{}", seen.last().unwrap());
}

/// Who shuts it down in that moment wants it to stay so, as at any other time.
#[test]
fn a_keeper_that_is_shut_down_before_the_window_is_at_it_is_begun_at_a_press() {
    let host = Client::new();
    let (mut app, list) = on_the_way_over(&host);
    host.ok(&["shutdown"]);
    list.release();
    watch(&mut app, "the word that it has ended", |scene| scene.contains("\nbutton begin "));
    std::thread::sleep(Duration::from_secs(4));
    assert!(keeper(&host).is_none() && app.scene().contains("\nbutton begin "), "{}", app.scene());
    app.click("button begin");
    watch(&mut app, "the card that says what happened", |scene| scene.contains(CARD) && names(scene) == ["Server"]);
}

/// A phone that comes back at once, or a command, begins the third before the
/// window looks. It has no tab before it is asked for them: the window took it
/// for the one it had asked, and said over an empty list that they are back.
#[test]
fn a_keeper_that_something_else_begins_in_that_moment_has_the_tabs_too() {
    let host = Client::new();
    let (mut app, list) = on_the_way_over(&host);
    let second = kill_keeper(&host);
    until(|| !runs(&second));
    begun_by_a_command(&host);
    list.release();
    watch(&mut app, "the card that says what happened", |scene| scene.contains(CARD) && names(scene) == ["Server"]);
}

/// The same with another computer in front: the list goes on with what is open
/// here.
#[test]
fn a_keeper_that_something_else_begins_behind_another_computer_has_the_tabs_too() {
    let pair = Pair::new();
    let (mut app, list) = super::computers::both_and_list(&pair);
    app.back_to("studio.Atlas");
    see(&mut app, "active-computer studio ");
    list.hold();
    let first = kill_keeper(&pair.here);
    until(|| keeper(&pair.here).is_some_and(|next| next != first && runs(&next)) && tabs(&pair.here) == 2);
    let second = kill_keeper(&pair.here);
    until(|| !runs(&second));
    begun_by_a_command(&pair.here);
    list.release();
    watch(&mut app, "the card that says what happened", |scene| scene.contains(CARD));
    until(|| tabs(&pair.here) == 2);
}

/// A window that cannot tell which Keeper it has says so, and after ten
/// seconds what to do about it, for the programs run on. With the Keeper gone
/// they do not, and it says that.
#[test]
fn a_window_out_of_touch_promises_nothing_of_programs_whose_keeper_ended() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Server");
    let mut app = open(&host);
    see(&mut app, "\npane 1 ");
    let identity = host.0.join("r/keeper.pid");
    let pid = keeper(&host).unwrap();
    // In its place the living Keeper cannot repair it.
    std::fs::remove_file(&identity).unwrap();
    std::fs::create_dir(&identity).unwrap();
    let engine = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap();
    for pid in [engine.trim(), &pid] {
        watch(&mut app, "the word that it lost touch", |scene| pid == engine.trim() || scene.contains("\nkeeper unverified "));
        assert!(Command::new("kill").args(["-KILL", pid]).status().unwrap().success());
    }
    let seen = watch(&mut app, "the word that it has ended", |scene| scene.contains("\nbutton begin "));
    std::thread::sleep(Duration::from_secs(11));
    let last = app.scene();
    assert!(seen.iter().chain([&last]).all(|scene| !scene.contains(UNTRUE)), "{last}");
    std::fs::remove_dir(&identity).unwrap();
    app.click("button begin");
    watch(&mut app, "the tab that was open", |scene| scene.contains("\npane 1 ") && names(scene) == ["Server"]);
}

/// The window alone holds what is typed in a file and in a reply to a pull
/// request.
#[test]
fn an_open_file_stands_there_with_what_is_typed_in_it_once_the_tabs_are_back() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    kill_keeper(&host);
    watch(&mut app, "the card that says what happened", |scene| scene.contains(CARD));
    app.click("ended ok");
    keeps_the_draft(&host, &mut app);
    see(&mut app, "\ntab 1 ");
    see(&mut app, "\ntab 2 ");
}
