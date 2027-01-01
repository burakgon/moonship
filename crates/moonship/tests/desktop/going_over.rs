//! A window of its own whose computer does not answer: it says so as the main
//! one does, and goes on once it does. Where another Keeper runs there by
//! then, and every Terminal is another, it goes over to that with what was
//! written in it.
use super::along::{message, open_file, text, workspace};
use super::closing::{ANSWERED, toasts};
use super::computers::{both, both_and_list, works_in};
use super::keeper_ended::kill_keeper;
use super::own_window::{keys_to, main_window, numbers, open, project, within};
use super::pages::{BROWSER, done, page_tabs, pages, tabs};
use super::placing::program;
use super::shipping::{git_in, repository};
use super::talking::{composer, play};
use super::*;

const ENDED: &str = "Moonship’s background program ended. Bringing your tabs back…\n";
const CARD: &str = "\nended card ";

/// The words of the tab in front.
pub(super) fn front(app: &mut App) -> String {
    let (_, front) = tabs(app);
    let scene = app.scene();
    let tab = scene.lines().find(|line| line.starts_with(&format!("tab {front} ")));
    tab.and_then(|line| line.splitn(8, ' ').nth(7)).unwrap_or_default().to_owned()
}

/// Whether nothing is away for a window, and the screens it shows are there.
fn answers(app: &mut App) -> bool {
    let scene = app.scene();
    !scene.contains("\nlink ") && scene.lines().all(|line| !line.starts_with("bridge ") || line.ends_with(" online"))
}

/// Goes to a row of the list, and waits until that is in front: a window of
/// its own is asked for on the computer that is.
#[track_caller]
fn stands_at(app: &mut App, row: &str) {
    app.back_to(row);
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("workspace {row} ")) && line.contains(" front ")));
}

/// Waits until a window has the Terminal of this name in front, and what is
/// typed there reaches it.
#[track_caller]
pub(super) fn works(app: &mut App, host: &Client, name: &str, words: &str) {
    until(|| front(app) == name && answers(app));
    let id = tabs(app).1;
    see(app, &format!("\npane {id} "));
    app.ask(&format!("commit {words}"));
    until_written(host, &id, words);
}

/// Opens a file in the window at hand and writes in it, and saves nothing.
#[track_caller]
fn writes(app: &mut App, name: &str, words: &str) {
    app.ask("focus in");
    open_file(app, name);
    app.ask("select-all");
    app.ask(&format!("commit {words}"));
}

/// Goes to a file by its tab, and tells what it says.
#[track_caller]
fn reads(app: &mut App, name: &str) -> String {
    app.click(&format!("file-tab {name}"));
    until(|| app.scene().contains("\nfiles-lines "));
    text(app)
}

/// Every window goes over to the Keeper that follows one that was killed,
/// each to the tab it had in front, though that has another number now. What
/// was written there and not saved is there still, a search among what is gone
/// is not, and what happened is said once: in the window the person has before
/// them.
#[test]
fn a_window_of_its_own_goes_on_with_the_tab_it_had_and_what_was_written_as_another_keeper_follows() {
    let host = Client::new();
    let gone = terminal_in(&host, "Orbit", "Gone");
    let [there, _] = ["Shell", "Server"].map(|name| terminal_in(&host, "Orbit", name));
    let beside = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["close", &gone]);
    std::fs::write(host.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    let mut app = main_window(&host, &there);
    let own = open(&mut app, &workspace(&host, "Orbit"));
    see(&mut app, &format!("\npane {beside} "));
    within(&mut app, own, |app| {
        writes(app, "notes.txt", "not saved");
        let ids = tabs(app).0;
        app.click(&format!("tab {}", ids[1]));
        works(app, &host, "Server", "before");
    });
    // What the Core has in front is not what that window shows.
    app.click(&format!("tab {beside}"));
    works(&mut app, &host, "Notes", "here");
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        app.ask("go-to-terminal");
        see(app, "\nsearch everything ");
    });

    kill_keeper(&host);
    let mut told = false;
    within(&mut app, own, |app| {
        until(|| {
            let scene = app.scene();
            told |= scene.contains(ENDED);
            scene.contains(CARD)
        });
        assert!(told, "nothing said what went on");
        assert!(!app.scene().contains("\nsearch everything "), "{}", app.scene());
        app.click("ended ok");
        works(app, &host, "Server", "after");
        assert_eq!(reads(app, "notes.txt"), "not saved");
    });
    until(|| front(&mut app) == "Notes");
    // Said once, and each has its own as before.
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(!app.scene().contains(CARD) && !app.scene().contains("\nfile-tab "), "{}", app.scene());
    assert_eq!(numbers(&mut app), [1, own]);

    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1]);
    app.back_to("local.Orbit");
    assert_eq!(reads(&mut app, "notes.txt"), "not saved");
}

/// With the keys elsewhere the main window says it, and the others say
/// nothing.
#[test]
fn what_happened_to_the_background_program_is_said_in_the_main_window_where_no_other_is_in_front() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, None);
    kill_keeper(&host);
    see(&mut app, CARD);
    within(&mut app, own, |app| {
        works(app, &host, "Shell", "after");
        assert!(!app.scene().contains(CARD), "{}", app.scene());
    });
}

/// The main window goes on with the tab it had too where another has the keys,
/// and with them what the computer has in front: in sight, closed or
/// minimized.
#[test]
fn the_main_window_goes_on_with_the_tab_it_had_whichever_window_has_the_keys() {
    for sight in ["beside", "closed", "minimized"] {
        let host = Client::new();
        let gone = terminal_in(&host, "Orbit", "Gone");
        terminal_in(&host, "Orbit", "Shell");
        let [_, had] = ["Notes", "Logs"].map(|name| terminal_in(&host, "Atlas", name));
        let beside = terminal_in(&host, "Comet", "Server");
        host.ok(&["close", &gone]);
        let mut app = main_window(&host, &beside);
        let own = open(&mut app, &workspace(&host, "Comet"));
        app.back_to("local.Atlas");
        app.click(&format!("tab {had}"));
        works(&mut app, &host, "Logs", "before");
        match sight {
            "closed" => drop(app.ask("command 347")),
            "minimized" => drop(app.ask("minimized on")),
            _ => {}
        }
        keys_to(&mut app, Some(own));
        within(&mut app, own, |app| {
            app.click(&format!("tab {beside}"));
            works(app, &host, "Server", "before");
        });

        kill_keeper(&host);
        within(&mut app, own, |app| {
            see(app, CARD);
            app.click("ended ok");
            works(app, &host, "Server", "after");
        });
        // Every number is another now.
        until(|| answers(&mut app) && !front(&mut app).is_empty() && tabs(&mut app).1 != had);
        assert_eq!(front(&mut app), "Logs", "{sight}: {}", app.scene());
        match sight {
            "closed" => within(&mut app, own, |app| drop(app.ask("command 348"))),
            "minimized" => drop(app.ask("minimized off")),
            _ => {}
        }
        works(&mut app, &host, "Logs", "after");
    }
}

/// So does it at the computer it is not at: what it had there is in front as
/// it goes back.
#[test]
fn the_main_window_finds_the_tab_it_had_at_a_computer_whose_background_program_ended_meanwhile() {
    let pair = Pair::new();
    let mut app = both(&pair);
    let [_, had] = ["One", "Two"].map(|name| terminal_in(&pair.here, "Atlas", name));
    let beside = terminal_in(&pair.here, "Comet", "Server");
    until(|| app.row("local.Comet").is_some());
    let own = open(&mut app, &workspace(&pair.here, "Comet"));
    app.back_to("local.Atlas");
    app.click(&format!("tab {had}"));
    works(&mut app, &pair.here, "Two", "before");
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "there");
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        app.click(&format!("tab {beside}"));
        works(app, &pair.here, "Server", "before");
    });
    kill_keeper(&pair.here);
    within(&mut app, own, |app| {
        see(app, CARD);
        app.click("ended ok");
        works(app, &pair.here, "Server", "after");
    });
    until(|| app.row("local.Atlas").is_some_and(|row| row.terminal != "0"));
    app.menu_from("button computers");
    app.choose(if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" });
    see(&mut app, "active-computer local ");
    until(|| answers(&mut app) && !front(&mut app).is_empty());
    assert_eq!(front(&mut app), "Two", "{}", app.scene());
    works(&mut app, &pair.here, "Two", "after");
}

/// The main window is at another computer: a window of its own here says what
/// goes on, and is at the tab it had once all of them are back.
#[test]
fn a_window_of_its_own_goes_on_at_this_computer_with_the_main_one_at_another() {
    let pair = Pair::new();
    let mut app = both(&pair);
    let last = ["One", "Two", "Three", "Four"].map(|name| terminal_in(&pair.here, "Atlas", name))[3].clone();
    app.back_to("local.Atlas");
    until(|| tabs(&mut app).0.contains(&last));
    let own = open(&mut app, &workspace(&pair.here, "Atlas"));
    within(&mut app, own, |app| {
        app.click(&format!("tab {last}"));
        works(app, &pair.here, "Four", "before");
    });
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "there");
    keys_to(&mut app, Some(own));
    kill_keeper(&pair.here);
    within(&mut app, own, |app| {
        see(app, ENDED);
        see(app, CARD);
        assert_eq!((front(app).as_str(), tabs(app).0.len()), ("Four", 5), "{}", app.scene());
        app.click("ended ok");
        works(app, &pair.here, "Four", "after");
    });
    pair.here.ok(&["shutdown"]);
    within(&mut app, own, |app| {
        see(app, "Moonship’s background program has ended\n");
        app.click("button begin");
        works(app, &pair.here, "Four", "once more");
    });
}

/// The pages of the browser are the window's own: a tab each again as one
/// comes back to this computer, whose background program ended while another
/// was in front. So is the page of a window of its own that a question held up
/// meanwhile, and that closed before it was over.
#[test]
fn pages_of_the_browser_stay_as_the_background_program_ends_behind_another_computer() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.ask("page on");
    for (row, count) in [("local.Atlas", 1), ("local.Orbit", 2)] {
        app.back_to(row);
        app.ask("focus in");
        app.add_tab("Browser");
        until(|| pages(&mut app).len() == count);
    }
    let own = open(&mut app, &workspace(&pair.here, "Orbit"));
    within(&mut app, own, |app| {
        until(|| pages(app).len() == 1);
        app.click("tab 1");
        app.ask("command 7");
        see(app, "\nclose card ");
    });
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "there");
    keys_to(&mut app, Some(1));

    kill_keeper(&pair.here);
    see(&mut app, CARD);
    app.click("ended ok");
    within(&mut app, own, |app| {
        see(app, "\nclose card ");
        app.ask("quit");
    });
    until(|| numbers(&mut app) == [1]);
    // An agent opens one more before the window was back.
    until(|| app.row("local.Atlas").is_some());
    app.ask("page agent 2 http://localhost:5173/");
    app.back_to("local.Atlas");
    until(|| pages(&mut app).len() == 3 && tabs(&mut app).0 == ["2", BROWSER]);
    app.click("tab-browser strip");
    until(|| page_tabs(&mut app).0.len() == 2);
    app.back_to("local.Orbit");
    until(|| tabs(&mut app).0 == ["1", BROWSER]);
    let done = done(&mut app);
    assert!(!done.contains("close "), "{done}");
}

/// What is left open in the main window holds up none that a person has
/// before them.
#[test]
fn what_is_open_in_the_main_window_makes_room_where_another_waits_for_it() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    let own = open(&mut app, &workspace(&host, "Orbit"));
    app.click("button settings");
    see(&mut app, "\nsetting search ");
    keys_to(&mut app, Some(own));
    kill_keeper(&host);
    within(&mut app, own, |app| {
        see(app, CARD);
        app.click("ended ok");
        works(app, &host, "Shell", "after");
    });
    until(|| front(&mut app) == "Notes" && answers(&mut app));
}

/// One that was shut down is begun again at a press alone, in whichever
/// window that is.
#[test]
fn a_keeper_that_was_shut_down_is_begun_again_from_a_window_of_its_own() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &there);
    let own = open(&mut app, &workspace(&host, "Orbit"));
    host.ok(&["shutdown"]);
    within(&mut app, own, |app| {
        see(app, "Moonship’s background program has ended\n");
        app.click("button begin");
        works(app, &host, "Shell", "again");
        assert!(!app.scene().contains(CARD), "{}", app.scene());
    });
    until(|| front(&mut app) == "Notes" && answers(&mut app));
}

/// What a window opened for is on its way to it as the background program
/// ends, and it goes over before it has that: it is there with the tabs that
/// came back.
#[test]
fn what_is_on_its_way_to_a_window_as_the_background_program_ends_is_there_with_the_next() {
    for held in ["give", "part"] {
        let host = Client::new();
        let there = terminal_in(&host, "Orbit", "Shell");
        std::fs::write(host.0.join("Orbit/notes.txt"), "Original\n").unwrap();
        terminal_in(&host, "Atlas", "Notes");
        let mut app = main_window(&host, &there);
        writes(&mut app, "notes.txt", "not saved");
        let hold = host.0.join("hold");
        std::fs::write(&hold, "").unwrap();
        app.ask(&format!("hold-back {held} {}", hold.display()));
        let own = super::along::begin(&mut app, &workspace(&host, "Orbit"));
        keys_to(&mut app, None);
        kill_keeper(&host);
        see(&mut app, CARD);
        app.click("ended ok");
        std::fs::remove_file(&hold).unwrap();
        within(&mut app, own, |app| {
            until(|| front(app) == "Shell" || app.scene().contains("\nfile-tab notes.txt "));
            assert_eq!(reads(app, "notes.txt"), "not saved");
        });
        until(|| front(&mut app) == "Notes");
        assert!(!app.scene().contains("\nfile-tab "), "{}", app.scene());
    }
}

/// A question in front holds a window up on its way over to the next Keeper.
/// What another gives it meanwhile, which is there already, waits for it.
#[test]
fn what_a_window_gives_to_one_that_is_held_up_waits_until_that_is_over_too() {
    let host = Client::new();
    let orbit = repository(&host, "Orbit");
    git_in(&orbit, &host.0, &["worktree", "add", "-q", "-b", "fix", "../fix"]);
    std::fs::write(host.0.join("fix/README.md"), "one\ntwo\n").unwrap();
    let [_, fix, _] = [("Orbit", "Shell"), ("fix", "Fix"), ("Atlas", "Notes")].map(|(folder, name)| terminal_in(&host, folder, name));
    let mut app = main_window(&host, &fix);
    let shared = open(&mut app, &project(&host, "Orbit"));
    let own = open(&mut app, &workspace(&host, "Orbit"));
    within(&mut app, own, |app| {
        works(app, &host, "Shell", "before");
        writes(app, "README.md", "not saved");
    });
    within(&mut app, shared, |app| {
        app.ask("focus in");
        see(app, "\nship message ");
        app.click("ship message");
        app.ask("commit Half a thought");
        app.click(&format!("pane {fix}"));
        works(app, &host, "Fix", "there");
        app.ask("command 7");
        see(app, "\nclose card ");
    });
    keys_to(&mut app, None);

    kill_keeper(&host);
    see(&mut app, CARD);
    within(&mut app, own, |app| {
        until(|| answers(app) && app.scene().contains("\nfile-tab README.md "));
        assert_eq!(text(app), "not saved");
        app.ask("quit");
    });
    until(|| numbers(&mut app) == [1, shared]);
    within(&mut app, shared, |app| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let scene = app.scene();
        assert!(scene.contains("\nclose card ") && scene.contains("\nlink "), "{scene}");
        assert_eq!(message(app), "Half a thought");
        app.click("close cancel");
        works(app, &host, "Fix", "after");
        app.back_to("local.Orbit");
        assert_eq!(reads(app, "README.md"), "not saved");
    });
}

/// Until a window that is held up is over, it shows what it did, and the
/// chat in it says what goes on.
#[test]
fn a_chat_stays_in_sight_in_a_window_that_is_held_up() {
    let host = Client::new();
    let chat = play(&host, ANSWERED);
    terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &chat);
    let own = open(&mut app, &workspace(&host, "Orbit"));
    let said = " It is faster.";
    within(&mut app, own, |app| {
        app.ask("focus in");
        see(app, said);
        app.ask("command 7");
        see(app, "\nclose card ");
    });
    keys_to(&mut app, None);
    kill_keeper(&host);
    see(&mut app, CARD);
    within(&mut app, own, |app| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let scene = app.scene();
        assert!(scene.contains("\nclose card ") && scene.contains(" lost | Moonship’s background program ended.") && scene.contains(said), "{scene}");
    });
}

/// The page of a pull request with a reply that was not sent.
#[test]
fn a_reply_to_a_pull_request_is_there_with_the_next_background_program() {
    use super::pull_page::{a_reply_begun, front, reply};
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1280 800");
    terminal_in(&host, "Atlas", "Notes");
    until(|| app.row("local.Atlas").is_some());
    let pull = front(&app.scene());
    let own = open(&mut app, &workspace(&host, "Orbit"));
    within(&mut app, own, |app| until(|| reply(app).0 == "Half a thought"));
    keys_to(&mut app, None);
    kill_keeper(&host);
    see(&mut app, CARD);
    within(&mut app, own, |app| {
        until(|| answers(app) && app.scene().contains(&format!("\n{pull} ")));
        app.click(&pull);
        until(|| app.scene().contains("\npr reply-0 "));
        assert_eq!(reply(app).0, "Half a thought");
    });
}

/// A workspace of another computer in a window of its own, with the main one
/// at this computer: it says that the connection is gone, which is made again
/// at a press there, and shows what it did. It goes over by itself once
/// another Keeper runs there, to what that has open in its workspace.
#[test]
fn a_workspace_of_another_computer_in_its_own_window_says_when_it_is_away_and_comes_back() {
    let pair = Pair::new();
    let mut app = both(&pair);
    std::fs::write(pair.there.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "first");
    let own = open(&mut app, &workspace(&pair.there, "Orbit"));
    within(&mut app, own, |app| writes(app, "notes.txt", "not saved"));
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "here");
    within(&mut app, own, |app| app.click("tab 1"));

    pair.run(&["bridge", "disconnect", "studio"]);
    within(&mut app, own, |app| {
        see(app, " studio is not connected\n");
        // What the Terminal showed stays, and nothing typed goes anywhere.
        see(app, "\npane 1 ");
        app.ask("commit LOST");
        app.click("button connect");
        works(app, &pair.there, "Orbit shell", "goes on");
        assert_eq!(reads(app, "notes.txt"), "not saved");
        app.click("tab 1");
    });
    let read = pair.there.ok(&["read", "1"]);
    assert!(read.contains("first") && !read.contains("LOST"), "{read}");
    works_in(&mut app, &pair, "local.Atlas", "2", "still here");

    pair.there.ok(&["shutdown"]);
    terminal_in(&pair.there, "Comet", "Another");
    terminal_in(&pair.there, "Orbit", "Next");
    within(&mut app, own, |app| {
        works(app, &pair.there, "Next", "there again");
        assert_eq!(reads(app, "notes.txt"), "not saved");
    });
    assert!(!pair.there.ok(&["read", "1"]).contains("there again"));
    works_in(&mut app, &pair, "local.Atlas", "2", "as before");
}

/// Where that cannot be the window whose button was pressed says why, also
/// with the main one closed: no other window has the row that says it.
#[test]
fn why_a_computer_does_not_answer_is_said_in_the_window_that_asked_for_it() {
    let pair = Pair::new();
    let mut app = both(&pair);
    stands_at(&mut app, "studio.Orbit");
    let there = open(&mut app, &workspace(&pair.there, "Orbit"));
    stands_at(&mut app, "local.Atlas");
    let here = open(&mut app, &workspace(&pair.here, "Orbit"));
    keys_to(&mut app, Some(1));
    app.ask("command 347");
    until(|| super::own_window::windows(&mut app)[0].contains(" away "));
    let says = |app: &mut App, button: &str, words: &str| {
        app.click(&format!("button {button}"));
        until(|| toasts(app).iter().any(|toast| toast.starts_with(words)));
        // One can ask again.
        until(|| app.scene().contains(&format!("\nbutton {button} ")));
    };

    let ssh = pair.here.0.join("ssh");
    std::fs::remove_file(&ssh).unwrap();
    program(&ssh, "echo 'dev@studio: Permission denied (publickey).' >&2\nexit 255");
    pair.run(&["bridge", "disconnect", "studio"]);
    within(&mut app, there, |app| {
        see(app, " studio is not connected\n");
        says(app, "connect", "studio did not connect. The key was refused.");
    });
    assert!(within(&mut app, here, toasts).is_empty());

    pair.here.ok(&["shutdown"]);
    within(&mut app, here, |app| see(app, "Moonship’s background program has ended\n"));
    // Where its number would be written it cannot be.
    let number = pair.here.0.join("r/keeper.pid");
    let _ = std::fs::remove_file(&number);
    std::fs::create_dir(&number).unwrap();
    within(&mut app, here, |app| says(app, "begin", "Moonship’s background program does not start: "));
    std::fs::remove_dir(&number).unwrap();
    within(&mut app, here, |app| {
        app.click("button begin");
        until(|| answers(app));
    });
    assert!(toasts(&mut app).is_empty(), "{:?}", toasts(&mut app));
}

/// A chat says over its field that its computer is away in a window of its
/// own too, and the button there connects it again.
#[test]
fn a_chat_in_a_window_of_its_own_leads_back_to_its_computer() {
    let pair = Pair::new();
    let mut app = both(&pair);
    let chat = play(&pair.there, ANSWERED);
    stands_at(&mut app, "studio.Orbit");
    let own = open(&mut app, &workspace(&pair.there, "Orbit"));
    app.back_to("local.Atlas");
    within(&mut app, own, |app| {
        app.ask("focus in");
        app.click(&format!("tab {chat}"));
        see(app, " It is faster.");
        app.ask("commit Half a thought");
        until(|| composer(app) == "Half a thought");
        pair.run(&["bridge", "disconnect", "studio"]);
        until(|| app.scene().lines().any(|line| line.starts_with("talk-notice ") && line.ends_with(" lost | studio is not connected.")));
        app.click("talk-dock reach");
        until(|| answers(app) && !app.scene().contains("\ntalk-notice "));
        assert_eq!(composer(app), "Half a thought");
    });
}

/// The computer in front of the main window restarted. Neither that one nor
/// a window of its own there goes to other Terminals by itself: both say that
/// it is away, and a press in either brings both back.
#[test]
fn a_computer_that_was_restarted_while_in_front_is_gone_back_to_at_a_press() {
    for with_own in [false, true] {
        let pair = Pair::new();
        let mut app = both(&pair);
        app.back_to("studio.Orbit");
        works_in(&mut app, &pair, "studio.Orbit", "1", "first");
        let own = with_own.then(|| open(&mut app, &workspace(&pair.there, "Orbit")));
        pair.there.ok(&["shutdown"]);
        for folder in ["Orbit", "Atlas"] {
            terminal_in(&pair.there, folder, "Next");
        }
        for window in [1].into_iter().chain(own) {
            within(&mut app, window, |app| {
                see(app, " studio is not connected\n");
                app.ask("commit LOST");
            });
        }
        if own.is_some() {
            // What is open in the main window makes room for the one in front.
            app.click("button settings");
            see(&mut app, "\nsetting search ");
            keys_to(&mut app, own);
        }
        within(&mut app, own.unwrap_or(1), |app| {
            app.click("button connect");
            works(app, &pair.there, "Next", "goes on");
        });
        until(|| front(&mut app) == "Next" && answers(&mut app));
        for id in ["1", "2"] {
            assert!(!pair.there.ok(&["read", id]).contains("LOST"));
        }
    }
}

/// The same press, before the main window knows that another Keeper runs
/// there: Settings, open in it, took that for a person who went elsewhere.
#[test]
fn a_press_in_a_window_of_its_own_before_the_list_tells_of_the_restart_is_not_lost() {
    let pair = Pair::new();
    let (mut app, list) = both_and_list(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "first");
    let own = open(&mut app, &workspace(&pair.there, "Orbit"));
    app.click("button settings");
    see(&mut app, "\nsetting search ");
    keys_to(&mut app, Some(own));
    list.hold();
    pair.there.ok(&["shutdown"]);
    for folder in ["Orbit", "Atlas"] {
        terminal_in(&pair.there, folder, "Next");
    }
    within(&mut app, own, |app| {
        see(app, " studio does not answer. Retrying…\n");
        app.click("button connect");
    });
    list.release();
    within(&mut app, own, |app| works(app, &pair.there, "Next", "goes on"));
    until(|| front(&mut app) == "Next" && answers(&mut app));
}

/// A file with words that are not saved is there again as one comes back to
/// its computer, also where that restarted while another was in front.
#[test]
fn a_file_not_saved_is_there_again_once_its_computer_was_restarted_behind_another() {
    let pair = Pair::new();
    let mut app = both(&pair);
    std::fs::write(pair.there.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "first");
    writes(&mut app, "notes.txt", "not saved");
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "here");
    pair.there.ok(&["shutdown"]);
    let next = terminal_in(&pair.there, "Orbit", "Next");
    until(|| app.row("studio.Atlas").is_some_and(|row| row.terminal == "0") && app.row("studio.Orbit").is_some_and(|row| row.terminal == next));
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", &next, "again");
    assert_eq!(reads(&mut app, "notes.txt"), "not saved");
}
