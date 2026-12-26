//! The updates of agents on the Agents page, from the press to the end
//! (ADR 0069). Their computer keeps and runs them, in Terminals nobody
//! sees; the page tells each in its row and over the list, and is told
//! again whenever it opens. Stand-ins take the agents' places, a folder the
//! addresses', and a proxy that is not there the network's.
use super::keeper_ended::goes_down;
use super::talking::press;
use super::versions::{answered, at_work, bar_says, claude, codex, guarded, line, open_page, row_ends, shows, tabs, updates, version_of, window, working};
use super::*;
use crate::stand_ins::pi_by_npm;
use std::time::{Duration, Instant};

const ESCAPE: u16 = 0x35;
const RETURN: u16 = 0x24;

/// What stands after the place of the line that begins with `start`.
fn after_place(app: &mut App, start: &str) -> String {
    let line = line(app, start);
    let words = start.trim_end().split(' ').count() + 4;
    line.splitn(words + 1, ' ').nth(words).unwrap_or_default().to_owned()
}

/// How the update of `profile` stands over the list, as `turns | Codex |
/// 0.178.0 → 0.179.0 | Updating to 0.179.0…`; empty where it has no row.
pub(super) fn goes(app: &mut App, profile: &str) -> String {
    after_place(app, &format!("agents-going-row {profile} "))
}

#[track_caller]
pub(super) fn goes_so(app: &mut App, profile: &str, wanted: &str) {
    let deadline = patience();
    while goes(app, profile) != wanted {
        assert!(Instant::now() < deadline, "{profile} never stands as {wanted:?}: {}", app.scene());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What the first line of the place over the list says: how it is marked,
/// its words and what stands after them.
pub(super) fn in_all(app: &mut App) -> String {
    after_place(app, "agents-going ")
}

#[track_caller]
pub(super) fn in_all_so(app: &mut App, wanted: &str) {
    let deadline = patience();
    while in_all(app) != wanted {
        assert!(Instant::now() < deadline, "it never says {wanted:?}: {}", app.scene());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until the bar at the window's bottom says that of what goes on: its
/// word, and what each does.
#[track_caller]
fn bar_goes(app: &mut App, wanted: &str) {
    let deadline = patience();
    while after_place(app, "foot-updates updates ") != format!("going {wanted}") {
        assert!(Instant::now() < deadline, "the bar never says {wanted:?}: {}", app.scene());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The words on the buttons of `profile` over the list.
fn offered(app: &mut App, profile: &str) -> Vec<String> {
    let scene = app.scene();
    let buttons = scene.lines().filter(|line| line.starts_with("button agents-update-") && line.split(' ').nth(2) == Some(profile) && !line.contains("agents-update-all") && !line.contains("agents-update-where"));
    buttons.filter_map(|line| line.split_once(" | ")).map(|(_, words)| words.to_owned()).collect()
}

/// Presses Update on the row of `profile`, chosen, once it is behind.
#[track_caller]
fn press_update(app: &mut App, profile: &str, behind: &str) {
    row_ends(app, profile, behind);
    app.click(&format!("button agents-update {profile}"));
}

/// Every list a person or an agent reads of this computer's Terminals.
fn lists(host: &Client) -> [String; 3] {
    [host.ok(&["layout"]), host.ok(&["agents"]), host.ok(&["status"])]
}

pub(super) fn hold_updates(host: &Client) {
    std::fs::write(host.0.join("update-waits"), "").unwrap();
}

pub(super) fn let_them_go(host: &Client) {
    std::fs::remove_file(host.0.join("update-waits")).unwrap();
}

#[test]
fn an_update_is_told_on_the_page_from_the_press_to_its_end_and_nothing_opens_for_it() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    let before = lists(&host);
    hold_updates(&host);
    press_update(&mut app, "local.codex", "0.178.0 → 0.179.0");
    goes_so(&mut app, "local.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    // Its row in the list and the head of its profile tell it too, and
    // nothing offers to update it once more.
    row_ends(&mut app, "local.codex", "Updating to 0.179.0…");
    assert_eq!(version_of(&mut app, "local.codex"), "0.178.0 | Updating to 0.179.0…", "{}", app.scene());
    let scene = app.scene();
    assert!(!scene.contains("\nbutton agents-update local.codex ") && !scene.contains("\nbutton agents-update-all "), "{scene}");
    assert!(offered(&mut app, "local.codex").is_empty(), "{scene}");
    // It runs in no tab, in no list, and the page stays in front.
    until(|| updates(&host.0).len() == 1);
    assert_eq!(lists(&host), before);
    let_them_go(&host);
    // The new version with a check, on one line that goes by itself.
    in_all_so(&mut app, "updated | Codex is updated to 0.179.0 | ");
    assert!(line(&mut app, "agents-account local.codex ").contains(" updated | Codex | "), "{}", app.scene());
    row_ends(&mut app, "local.codex", "0.179.0");
    until(|| !app.scene().contains("\nagents-going"));
    until(|| version_of(&mut app, "local.codex") == "0.179.0 | Up to date");
    assert!(!line(&mut app, "agents-account local.codex ").contains(" updated |"), "{}", app.scene());
    assert_eq!(lists(&host), before);
    see(&mut app, "\nagents page ");
    assert_eq!(updates(&host.0), [format!("codex update codex={}/.codex note=none", host.0.display())]);
    answered(&host);
}

#[test]
fn an_agent_at_work_is_waited_for_and_what_runs_its_files_has_the_new_one_from_its_next_start() {
    let host = Client::new();
    pi_by_npm(&host.0, "1.9.0", "1.10.0");
    let mut app = window(&host);
    // Two of them at work: one stops, then the other.
    let agent = |name: &str| {
        let script = format!("printf '\\033]7501;state=working:app=pi\\007'; while [ ! -e \"$HOME/{name}-stops\" ]; do sleep 0.05; done; printf '\\033]7501;state=idle:app=pi\\007'; exec cat");
        assert!(guarded(&mut host.command(&["open", "--", "/bin/sh", "-c", &script])).output().unwrap().status.success());
    };
    agent("one");
    agent("two");
    until(|| working(&host, "pi") == 2);
    open_page(&mut app);
    press_update(&mut app, "local.pi", "1.9.0 → 1.10.0");
    goes_so(&mut app, "local.pi", "waits | Pi | 1.9.0 → 1.10.0 | Waits for 2 agents at work");
    assert_eq!(offered(&mut app, "local.pi"), ["Update Now", "Don’t Update"]);
    assert!(line(&mut app, "agents-account local.pi ").contains(" waits | Pi | "), "{}", app.scene());
    std::fs::write(host.0.join("one-stops"), "").unwrap();
    goes_so(&mut app, "local.pi", "waits | Pi | 1.9.0 → 1.10.0 | Waits for 1 agent at work");
    assert!(updates_of_pi(&host).is_empty());
    // The last is quiet: it begins by itself.
    std::fs::write(host.0.join("two-stops"), "").unwrap();
    in_all_so(&mut app, "updated | Pi is updated to 1.10.0 | 2 running agents have it from their next start");
    assert_eq!(updates_of_pi(&host).len(), 1);
    answered(&host);
}

fn updates_of_pi(host: &Client) -> Vec<String> {
    std::fs::read_to_string(host.0.join("versions.log")).unwrap_or_default().lines().filter(|line| line.starts_with("npm install -g ")).map(str::to_owned).collect()
}

#[test]
fn one_that_waits_is_taken_out_or_updated_at_once_as_the_person_says() {
    let host = Client::new();
    pi_by_npm(&host.0, "1.9.0", "1.10.0");
    let mut app = window(&host);
    at_work(&host, "pi");
    until(|| working(&host, "pi") == 1);
    open_page(&mut app);
    press_update(&mut app, "local.pi", "1.9.0 → 1.10.0");
    goes_so(&mut app, "local.pi", "waits | Pi | 1.9.0 → 1.10.0 | Waits for 1 agent at work");
    app.click("button agents-update-out local.pi");
    until(|| !app.scene().contains("\nagents-going"));
    // As before the press.
    press_update(&mut app, "local.pi", "1.9.0 → 1.10.0");
    goes_so(&mut app, "local.pi", "waits | Pi | 1.9.0 → 1.10.0 | Waits for 1 agent at work");
    assert!(updates_of_pi(&host).is_empty());
    app.click("button agents-update-now local.pi");
    in_all_so(&mut app, "updated | Pi is updated to 1.10.0 | 1 running agent has it from its next start");
    assert_eq!((working(&host, "pi"), updates_of_pi(&host).len()), (1, 1));
}

#[test]
fn one_laid_beside_the_agents_at_work_waits_for_none_of_them() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    let mut app = window(&host);
    at_work(&host, "claude");
    until(|| working(&host, "claude") == 1);
    open_page(&mut app);
    press_update(&mut app, "local.claude", "2.1.352 → 2.1.360");
    in_all_so(&mut app, "updated | Claude Code is updated to 2.1.360 | 1 running agent has it from its next start");
}

#[test]
fn an_updater_that_asks_is_answered_in_its_terminal_with_all_it_printed() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    app.ask("focus in");
    bar_says(&mut app, Some((1, "Codex 0.178.0 → 0.179.0")));
    std::fs::write(host.0.join("update-asks"), "").unwrap();
    open_page(&mut app);
    let before = tabs(&host);
    press_update(&mut app, "local.codex", "0.178.0 → 0.179.0");
    goes_so(&mut app, "local.codex", "asks | Codex | 0.178.0 → 0.179.0 | It asks “Update now? [y/N]”");
    assert_eq!(offered(&mut app, "local.codex"), ["Answer…"]);
    row_ends(&mut app, "local.codex", "It asks something");
    assert_eq!(tabs(&host), before);
    // The bar says so as well, whatever is in front.
    bar_goes(&mut app, "An update asks something | Codex: It asks “Update now? [y/N]”");
    // Answer… brings its Terminal to the front: the page goes.
    app.click("button agents-update-answer local.codex");
    until(|| tabs(&host).len() == before.len() + 1);
    let id = tabs(&host).into_iter().find(|id| !before.contains(id)).unwrap();
    until(|| !app.scene().contains("\nagents page ") && app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Update Codex")));
    shows(&host, &id, "Update now? [y/N]");
    app.ask("commit y");
    press(&mut app, RETURN, 0, ["\r"; 3]);
    // Seen, it says what it brought and waits for Return as it ever did.
    shows(&host, &id, "Press Return to close.");
    until(|| line(&mut app, "foot-updates ").is_empty());
    press(&mut app, RETURN, 0, ["\r"; 3]);
    until(|| tabs(&host) == before);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.179.0");
    assert!(!app.scene().contains("\nbutton agents-update"), "{}", app.scene());
    answered(&host);
}

/// What npm prints where a folder is not the person's.
const NO_RIGHTS: &str = "npm error code EACCES\nnpm error syscall rename\nnpm error path /usr/local/lib/node_modules/@earendil-works/pi-coding-agent\nnpm error errno -13\nnpm error A complete log of this run can be found in: /x/npm.log\n";

#[test]
fn a_failure_says_its_reason_shows_what_was_printed_and_is_tried_again() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    std::fs::write(host.0.join("update-fails"), "Downloading 0.179.0\ncurl: (6) Could not resolve host: chatgpt.com\n").unwrap();
    let mut app = window(&host);
    open_page(&mut app);
    let before = lists(&host);
    press_update(&mut app, "local.codex", "0.178.0 → 0.179.0");
    goes_so(&mut app, "local.codex", "failed | Codex | 0.178.0 → 0.179.0 | The network could not be reached. Check the connection, then try again.");
    assert_eq!(offered(&mut app, "local.codex"), ["Show Output", "Try Again"]);
    // Behind as before: its own Update is there again.
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    see(&mut app, "\nbutton agents-update local.codex ");
    // What it printed, in the page: to be read, selected and copied.
    app.click("button agents-update-output local.codex");
    until(|| after_place(&mut app, "agents-printed local.codex ").contains("curl: (6) Could not resolve host: chatgpt.com"));
    assert!(offered(&mut app, "local.codex").contains(&"Hide Output".to_owned()));
    assert!(!app.scene().contains("\nagents-account "), "{}", app.scene());
    app.click("button agents-printed-copy local.codex");
    let copied = app.ask("pasteboard").trim().replace("\\n", "\n");
    assert!(copied.contains("Downloading 0.179.0\ncurl: (6) Could not resolve host: chatgpt.com"), "{copied}");
    // Escape puts it away first, and the page only then.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents-printed "));
    see(&mut app, "\nagents-account local.codex ");
    assert_eq!(lists(&host), before);
    // Whatever came of it stands until it is put away or tried again.
    std::fs::remove_file(host.0.join("update-fails")).unwrap();
    app.click("button agents-update-again local.codex");
    in_all_so(&mut app, "updated | Codex is updated to 0.179.0 | ");
    assert_eq!(updates(&host.0).len(), 2);
    assert_eq!(lists(&host), before);
}

#[test]
fn a_folder_of_another_users_leaves_the_command_to_the_person() {
    let host = Client::new();
    pi_by_npm(&host.0, "1.9.0", "1.10.0");
    std::fs::write(host.0.join("update-fails"), NO_RIGHTS).unwrap();
    let mut app = window(&host);
    open_page(&mut app);
    press_update(&mut app, "local.pi", "1.9.0 → 1.10.0");
    goes_so(&mut app, "local.pi", "failed | Pi | 1.9.0 → 1.10.0 | /usr/local/lib/node_modules belongs to another user. Run the command yourself with sudo.");
    assert_eq!(offered(&mut app, "local.pi"), ["Show Output", "Copy Command"]);
    app.click("button agents-update-command local.pi");
    let copied = app.ask("pasteboard");
    assert!(copied.contains("/npm/bin/npm install -g --prefix ") && copied.trim().ends_with("@earendil-works/pi-coding-agent@latest"), "{copied}");
    // Put away, it is behind as before, and the place is gone.
    app.click("button agents-updates-away");
    until(|| !app.scene().contains("\nagents-going"));
    row_ends(&mut app, "local.pi", "1.9.0 → 1.10.0");
}

#[test]
fn it_goes_on_with_the_page_and_the_window_closed_and_is_told_when_either_opens_again() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    row_ends(&mut app, "local.claude", "2.1.352 → 2.1.360");
    hold_updates(&host);
    app.click("button agents-update-all local");
    in_all_so(&mut app, "turns | Updating 2 agents | 0 of 2 done");
    goes_so(&mut app, "local.claude", "turns | Claude Code | 2.1.352 → 2.1.360 | Updating to 2.1.360…");
    goes_so(&mut app, "local.codex", "waits | Codex | 0.178.0 → 0.179.0 | Waits for its turn");
    // The page closes and opens again.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    open_page(&mut app);
    goes_so(&mut app, "local.claude", "turns | Claude Code | 2.1.352 → 2.1.360 | Updating to 2.1.360…");
    // So does the window.
    drop(app);
    std::fs::rename(host.0.join("update-waits"), host.0.join("update-waits-codex")).unwrap();
    let mut app = App::launch(guarded(&mut host.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())));
    app.ask("resize 1280 800");
    open_page(&mut app);
    in_all_so(&mut app, "turns | Updating 2 agents | 1 of 2 done");
    goes_so(&mut app, "local.claude", "updated | Claude Code | 2.1.352 → 2.1.360 | Updated");
    goes_so(&mut app, "local.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    std::fs::remove_file(host.0.join("update-waits-codex")).unwrap();
    in_all_so(&mut app, "updated | 2 agents are updated | ");
    assert_eq!(updates(&host.0).len(), 2);
}

#[test]
fn two_windows_tell_the_same_and_either_can_say_what_happens() {
    let host = Client::new();
    pi_by_npm(&host.0, "1.9.0", "1.10.0");
    let mut one = window(&host);
    let mut two = App::launch(guarded(&mut host.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())));
    two.ask("resize 1000 700");
    at_work(&host, "pi");
    until(|| working(&host, "pi") == 1);
    for app in [&mut one, &mut two] {
        open_page(app);
        row_ends(app, "local.pi", "1.9.0 → 1.10.0");
    }
    one.click("button agents-update local.pi");
    for app in [&mut one, &mut two] {
        goes_so(app, "local.pi", "waits | Pi | 1.9.0 → 1.10.0 | Waits for 1 agent at work");
    }
    // The other takes it out: it is gone from both.
    two.click("button agents-update-out local.pi");
    until(|| !one.scene().contains("\nagents-going"));
    one.click("button agents-update local.pi");
    goes_so(&mut two, "local.pi", "waits | Pi | 1.9.0 → 1.10.0 | Waits for 1 agent at work");
    two.click("button agents-update-now local.pi");
    for app in [&mut one, &mut two] {
        in_all_so(app, "updated | Pi is updated to 1.10.0 | 1 running agent has it from its next start");
    }
    for app in [&mut one, &mut two] {
        until(|| !app.scene().contains("\nagents-going"));
        row_ends(app, "local.pi", "1.10.0");
    }
    assert_eq!(updates_of_pi(&host).len(), 1);
}

#[test]
fn one_cut_as_the_computer_goes_down_says_so_comes_back_as_no_tab_and_is_tried_again() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    row_ends(&mut app, "local.claude", "2.1.352 → 2.1.360");
    hold_updates(&host);
    app.click("button agents-update-all local");
    goes_so(&mut app, "local.claude", "turns | Claude Code | 2.1.352 → 2.1.360 | Updating to 2.1.360…");
    until(|| updates(&host.0).len() == 1);
    drop(app);
    goes_down(&host);
    let_them_go(&host);
    let mut app = App::launch(guarded(&mut host.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())));
    app.ask("resize 1280 800");
    // The Terminal there was comes back, and none for the update.
    until(|| tabs(&host).len() == 1);
    open_page(&mut app);
    for (profile, title, versions) in [("local.claude", "Claude Code", "2.1.352 → 2.1.360"), ("local.codex", "Codex", "0.178.0 → 0.179.0")] {
        goes_so(&mut app, profile, &format!("failed | {title} | {versions} | Not finished: Moonship ended"));
        assert_eq!(offered(&mut app, profile), ["Try Again"]);
    }
    assert_eq!((tabs(&host).len(), updates(&host.0).len()), (1, 1));
    // One is tried again, the other is left as it is.
    app.click("button agents-update-again local.codex");
    goes_so(&mut app, "local.codex", "updated | Codex | 0.178.0 → 0.179.0 | Updated");
    in_all_so(&mut app, "failed | 1 of 2 agents was updated | ");
    app.click("button agents-updates-away");
    until(|| !app.scene().contains("\nagents-going"));
    row_ends(&mut app, "local.claude", "2.1.352 → 2.1.360");
}

/// A Moonship of before was put back while one ran. It keeps none of them:
/// the update ended there and was heard by nobody, and the tab it was there
/// was closed. The Core that comes then finds it as if it ran on.
#[test]
fn one_that_ended_where_no_moonship_listened_is_told_as_neither_done_nor_not() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    let mut app = window(&host);
    open_page(&mut app);
    hold_updates(&host);
    press_update(&mut app, "local.codex", "0.178.0 → 0.179.0");
    goes_so(&mut app, "local.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    let kept = host.0.join("state/updates");
    let as_it_ran = std::fs::read_to_string(&kept).unwrap();
    let_them_go(&host);
    until(|| !kept.exists());
    std::fs::write(&kept, as_it_ran).unwrap();
    let core = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap();
    assert!(Command::new("kill").args(["-KILL", core.trim()]).status().unwrap().success());
    goes_so(&mut app, "local.codex", "failed | Codex | 0.178.0 → 0.179.0 | It ended without saying how it went.");
    // The list tells what is there, and nothing ran again for it.
    row_ends(&mut app, "local.codex", "0.179.0");
    assert_eq!((offered(&mut app, "local.codex"), updates(&host.0).len()), (vec!["Try Again".to_owned()], 1));
}

/// Two profiles run one program: it is updated once, by the name of its
/// agent, and both rows tell how it goes.
#[test]
fn a_program_behind_two_profiles_is_updated_once_and_both_rows_tell_it() {
    let host = Client::new();
    claude(&host.0, "2.1.352", "2.1.360");
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "[claude]\nname = Personal\n\n[claude@work]\nname = Work\n").unwrap();
    hold_updates(&host);
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.claude@work", "2.1.352 → 2.1.360");
    all_offered(&mut app, "Update 1 Agent");
    app.click("button agents-update local.claude@work");
    goes_so(&mut app, "local.claude@work", "turns | Claude Code | 2.1.352 → 2.1.360 | Updating to 2.1.360…");
    for profile in ["local.claude", "local.claude@work"] {
        assert!(line(&mut app, &format!("agents-account {profile} ")).contains(" turns | "), "{}", app.scene());
        row_ends(&mut app, profile, "Updating to 2.1.360…");
    }
    let_them_go(&host);
    in_all_so(&mut app, "updated | Claude Code is updated to 2.1.360 | ");
    for profile in ["local.claude", "local.claude@work"] {
        row_ends(&mut app, profile, "2.1.360");
    }
    assert_eq!(updates(&host.0).len(), 1);
}

/// A press is for what is on the screen: one made for New Profile once the
/// window heard of a newer Codex, and before it drew that, does not begin
/// the update that came to its place. Seen, that is pressed as any other.
#[test]
fn a_press_made_before_update_all_is_on_the_screen_begins_no_update() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.178.0");
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0");
    let seen = app.center_of("button agents-add local");
    app.ask(&format!("frame {}", host.0.join("head.png").display()));
    app.ask("still on");
    codex(&host.0, "0.178.0", "0.179.0");
    app.click("button agents-refresh");
    all_offered(&mut app, "Update 1 Agent");
    let [x, _, width, _] = app.place_of("button agents-update-all local");
    assert!((x..x + width).contains(&seen.0), "it came elsewhere than to {seen:?}: {}", app.scene());
    app.ask(&format!("click {} {}", seen.0, seen.1));
    std::thread::sleep(Duration::from_millis(300));
    let scene = app.scene();
    assert!(!scene.contains("\nagents-going ") && !scene.contains("\nagents-form add ") && updates(&host.0).is_empty(), "{scene}");
    app.ask("still off");
    app.click("button agents-update-all local");
    until(|| updates(&host.0).len() == 1);
}

const HERE: &str = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };

/// A window here that shows both computers, with a Terminal on each.
fn on_two(pair: &Pair) -> App {
    terminal_in(&pair.there, "Orbit", "Shell");
    terminal_in(&pair.here, "Orbit", "Shell");
    let mut app = App::launch(guarded(&mut pair.here.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())));
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some());
    app
}

/// Waits until the button at the head says so.
#[track_caller]
pub(super) fn all_offered(app: &mut App, words: &str) {
    let deadline = patience();
    while !line(app, "button agents-update-all ").ends_with(&format!(" | {words}")) {
        assert!(Instant::now() < deadline, "it never offers {words:?}: {}", app.scene());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What the tabs of the computers say.
fn computers(app: &mut App) -> Vec<String> {
    app.scene().lines().filter(|line| line.starts_with("agents-tab ")).filter_map(|line| line.split_once(" | ")).map(|(_, title)| title.to_owned()).collect()
}

pub(super) fn hold(host: &Client, program: &str) {
    std::fs::write(host.0.join(format!("update-waits-{program}")), "").unwrap();
}

pub(super) fn let_go(host: &Client, program: &str) {
    std::fs::remove_file(host.0.join(format!("update-waits-{program}"))).unwrap();
}

#[test]
fn one_press_updates_every_connected_computer_side_by_side_and_names_who_is_left_out() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        codex(&host.0, "0.178.0", "0.179.0");
        hold(host, "codex");
    }
    pi_by_npm(&pair.there.0, "1.9.0", "1.10.0");
    pair.here.ok(&["bridge", "add", "attic", "dev@attic"]);
    let mut app = on_two(&pair);
    app.ask("focus in");
    // The bar counts them as the button does.
    bar_says(&mut app, Some((3, &format!("{HERE}: Codex 0.178.0 → 0.179.0 ⏎ studio: Codex 0.178.0 → 0.179.0, Pi 1.9.0 → 1.10.0"))));
    open_page(&mut app);
    all_offered(&mut app, "Update 3 Agents on 2 Computers");
    assert_eq!(computers(&mut app), [format!("{HERE} · 1"), "studio · 2".to_owned()]);
    app.click("button agents-update-all local");
    // One on each at once; on one computer one after another.
    goes_so(&mut app, "local.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    goes_so(&mut app, "studio.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    goes_so(&mut app, "studio.pi", "waits | Pi | 1.9.0 → 1.10.0 | Waits for its turn");
    assert_eq!(in_all(&mut app), "turns | Updating 3 agents on 2 computers | 0 of 3 done", "{}", app.scene());
    see(&mut app, " | attic is not connected and is left out.\n");
    let here = HERE.replace("This", "this");
    bar_goes(&mut app, &format!("Updating 1 of 3… | Codex on {here}: Updating to 0.179.0… ⏎ Codex on studio: Updating to 0.179.0… ⏎ Pi on studio: Waits for its turn"));
    let_go(&pair.here, "codex");
    in_all_so(&mut app, "turns | Updating 3 agents on 2 computers | 1 of 3 done");
    bar_goes(&mut app, "Updating 2 of 3… | Codex on studio: Updating to 0.179.0… ⏎ Pi on studio: Waits for its turn");
    // A computer where all went well says so in one line.
    see(&mut app, &format!(" | {HERE} | Codex is updated\n"));
    assert_eq!(goes(&mut app, "local.codex"), "", "{}", app.scene());
    let_go(&pair.there, "codex");
    in_all_so(&mut app, "updated | 3 agents are updated on 2 computers | ");
    until(|| !app.scene().contains("\nagents-going"));
    until(|| computers(&mut app) == [HERE, "studio"]);
    assert!(!app.scene().contains("\nbutton agents-update-all "), "{}", app.scene());
    until(|| line(&mut app, "foot-updates ").is_empty());
    assert_eq!((updates(&pair.here.0).len(), updates(&pair.there.0).len(), updates_of_pi(&pair.there).len()), (1, 1, 1));
    answered(&pair.there);
}

#[test]
fn the_arrow_beside_it_updates_one_computer_alone_and_says_who_is_not_there() {
    let pair = Pair::new();
    codex(&pair.here.0, "0.178.0", "0.179.0");
    codex(&pair.there.0, "0.178.0", "0.179.0");
    pair.here.ok(&["bridge", "add", "attic", "dev@attic"]);
    let mut app = on_two(&pair);
    open_page(&mut app);
    all_offered(&mut app, "Update 2 Agents on 2 Computers");
    let menu = app.menu_from("button agents-update-where local");
    assert_eq!(menu, [format!("On {} · 1", HERE.replace("computer", "Computer")), "On studio · 1".to_owned(), "attic is not connected".to_owned()]);
    app.choose("On studio · 1");
    in_all_so(&mut app, "updated | Codex is updated to 0.179.0 on studio | ");
    assert_eq!((updates(&pair.here.0).len(), updates(&pair.there.0).len()), (0, 1));
    all_offered(&mut app, "Update 1 Agent");
}

#[test]
fn a_computer_lost_in_the_middle_goes_on_and_tells_how_it_went_once_it_is_back() {
    let pair = Pair::new();
    codex(&pair.there.0, "0.178.0", "0.179.0");
    hold_updates(&pair.there);
    let mut app = on_two(&pair);
    open_page(&mut app);
    all_offered(&mut app, "Update 1 Agent on studio");
    app.click("button agents-update-all local");
    goes_so(&mut app, "studio.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    pair.here.ok(&["bridge", "disconnect", "studio"]);
    goes_so(&mut app, "studio.codex", "waits | Codex | 0.178.0 → 0.179.0 | studio is not connected. It goes on there.");
    std::fs::write(pair.there.0.join("update-fails"), "error: the archive is damaged\n").unwrap();
    let_them_go(&pair.there);
    until(|| updates(&pair.there.0).len() == 1);
    pair.run(&["bridge", "connect", "studio"]);
    goes_so(&mut app, "studio.codex", "failed | Codex | 0.178.0 → 0.179.0 | The archive is damaged.");
    // The page speaks to it by its new way.
    std::fs::remove_file(pair.there.0.join("update-fails")).unwrap();
    app.click("button agents-update-again studio.codex");
    in_all_so(&mut app, "updated | Codex is updated to 0.179.0 on studio | ");
    until(|| !app.scene().contains("\nagents-going"));
    assert_eq!(updates(&pair.there.0).len(), 2);
}

/// Has the computer over there answer no more, as where a network goes: what
/// is dialed there from now on fails, until it is back.
pub(super) fn goes_away(pair: &Pair) {
    std::fs::write(pair.here.0.join("away"), "").unwrap();
    let held = std::fs::read_to_string(pair.here.0.join("connections")).unwrap();
    assert!(Command::new("kill").args(["-KILL", held.lines().last().unwrap()]).status().unwrap().success());
}

pub(super) fn comes_back(pair: &Pair) {
    std::fs::remove_file(pair.here.0.join("away")).unwrap();
}

/// What goes on on a computer that is away for a while, and comes back by
/// itself, neither failed nor is it lost: not on the page, however often that
/// is opened meanwhile, nor in the bar.
#[test]
fn an_update_on_a_computer_that_does_not_answer_for_a_while_is_kept_in_sight_and_told_to_its_end() {
    let pair = Pair::new();
    codex(&pair.here.0, "0.178.0", "0.179.0");
    codex(&pair.there.0, "0.178.0", "0.179.0");
    hold_updates(&pair.there);
    let mut app = on_two(&pair);
    app.ask("focus in");
    open_page(&mut app);
    all_offered(&mut app, "Update 2 Agents on 2 Computers");
    app.click("button agents-update-all local");
    in_all_so(&mut app, "turns | Updating 2 agents on 2 computers | 1 of 2 done");
    goes_so(&mut app, "studio.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    bar_goes(&mut app, "Updating 2 of 2… | Codex on studio: Updating to 0.179.0…");
    goes_away(&pair);
    for _ in 0..2 {
        see(&mut app, " | studio | Does not answer. Its updates go on there.\n");
        assert_eq!(goes(&mut app, "studio.codex"), "waits | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…", "{}", app.scene());
        assert_eq!(in_all(&mut app), "waits | Updating 2 agents on 2 computers | 1 of 2 done", "{}", app.scene());
        assert!(offered(&mut app, "studio.codex").is_empty(), "{}", app.scene());
        bar_goes(&mut app, "1 update waits | Codex: studio does not answer. It goes on there.");
        send_key(&mut app, ESCAPE, 0);
        until(|| !app.scene().contains("\nagents page "));
        bar_goes(&mut app, "1 update waits | Codex: studio does not answer. It goes on there.");
        open_page(&mut app);
    }
    let_them_go(&pair.there);
    until(|| pair.there.ok(&["agents", "versions", "codex"]).contains("0.179.0"));
    comes_back(&pair);
    in_all_so(&mut app, "updated | 2 agents are updated on 2 computers | ");
    until(|| line(&mut app, "foot-updates ").is_empty());
    until(|| !app.scene().contains("\nagents-going"));
    assert_eq!((updates(&pair.here.0).len(), updates(&pair.there.0).len()), (1, 1));
}

/// One that asks is said by the bar, on whichever computer it is.
#[test]
fn an_updater_that_asks_on_another_computer_is_said_by_the_bar_and_answered_there() {
    let pair = Pair::new();
    codex(&pair.there.0, "0.178.0", "0.179.0");
    std::fs::write(pair.there.0.join("update-asks"), "").unwrap();
    let mut app = on_two(&pair);
    app.ask("focus in");
    open_page(&mut app);
    all_offered(&mut app, "Update 1 Agent on studio");
    app.click("button agents-update-all local");
    bar_goes(&mut app, "An update asks something | Codex on studio: It asks “Update now? [y/N]”");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    app.click("foot-updates updates");
    see(&mut app, "\nupdates page ");
    until(|| line(&mut app, "updates-row studio.codex ").ends_with(" | 0.178.0 → 0.179.0 | It asks “Update now? [y/N]”"));
    app.click("button updates-answer studio.codex");
    see(&mut app, "active-computer studio ");
    until(|| app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Update Codex")));
    app.ask("commit y");
    press(&mut app, RETURN, 0, ["\r"; 3]);
    until(|| line(&mut app, "foot-updates ").is_empty());
    assert_eq!(updates(&pair.there.0).len(), 1);
}

#[test]
fn an_earlier_computer_is_left_out_of_all_with_the_way_to_update_it_and_has_its_own_button() {
    let pair = Pair::earlier("0.42");
    codex(&pair.here.0, "0.178.0", "0.179.0");
    codex(&pair.there.0, "0.178.0", "0.179.0");
    hold(&pair.here, "codex");
    let mut app = on_two(&pair);
    open_page(&mut app);
    all_offered(&mut app, "Update 1 Agent");
    until(|| computers(&mut app) == [format!("{HERE} · 1"), "studio · 1".to_owned()]);
    let menu = app.menu_from("button agents-update-where local");
    assert_eq!(menu, [format!("On {} · 1", HERE.replace("computer", "Computer")), "Update Moonship on studio".to_owned()]);
    super::sleeping::put_away(&mut app);
    app.click("button agents-update-all local");
    see(&mut app, " | studio has an older Moonship and is left out.\n");
    let_go(&pair.here, "codex");
    in_all_so(&mut app, &format!("updated | Codex is updated to 0.179.0 on {} | ", HERE.replace("This", "this")));
    assert!(updates(&pair.there.0).is_empty());
    app.click("agents-tab studio");
    row_ends(&mut app, "studio.codex", "0.178.0 → 0.179.0");
    see(&mut app, "The Moonship there is older: its updates open a Terminal.");
    all_offered(&mut app, "Update 1 Agent");
}

/// So does the Core of before on this computer, which an update of Moonship
/// leaves behind for a moment, or for as long as it cannot go: this version's
/// window has it open a Terminal, and asks it nothing it does not know.
#[test]
fn a_core_left_behind_by_an_update_updates_its_agents_in_a_terminal() {
    const OLDER: &str = "The Moonship there is older: its updates open a Terminal.";
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    hold_updates(&host);
    host.ok(&["open", "--", "cat"]);
    super::own_window::core_of_before(&host);
    let mut app = window(&host);
    open_page(&mut app);
    row_ends(&mut app, "local.codex", "0.178.0 → 0.179.0");
    see(&mut app, OLDER);
    // Whatever is heard of its Terminals and projects says the same of it.
    let beside = host.ok(&["open", "--", "cat"]);
    until(|| app.scene().contains(&format!("\ntab {} ", beside.trim())));
    host.ok(&["projects", "add", host.0.to_str().unwrap()]);
    let since = Instant::now();
    while since.elapsed() < Duration::from_millis(1500) {
        assert!(app.scene().contains(OLDER), "{}", app.scene());
        std::thread::sleep(Duration::from_millis(50));
    }
    press_update(&mut app, "local.codex", "0.178.0 → 0.179.0");
    until(|| app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Update Codex")));
    // What a computer refuses stands in a notice. The whole picture is not
    // looked at: it has the commits of this repository too.
    let refused = |app: &mut App| app.scene().lines().any(|line| line.starts_with("toast "));
    assert!(!refused(&mut app), "{}", app.scene());
    until(|| updates(&host.0).len() == 1);
    let_them_go(&host);
    until(|| line(&mut app, "foot-updates ").is_empty());
    assert_eq!(updates(&host.0).len(), 1);
}

/// The connection to an earlier computer goes over to the new Moonship there
/// without a break. What was asked of the one before is asked again all the same.
#[test]
fn an_earlier_computer_is_among_all_as_soon_as_its_moonship_is_updated_over_there() {
    let (pair, update) = Pair::before_an_update("0.42");
    for host in [&pair.here, &pair.there] {
        codex(&host.0, "0.178.0", "0.179.0");
    }
    let mut app = on_two(&pair);
    open_page(&mut app);
    until(|| computers(&mut app) == [format!("{HERE} · 1"), "studio · 1".to_owned()]);
    all_offered(&mut app, "Update 1 Agent");
    // What was asked as the window began has been answered.
    std::thread::sleep(Duration::from_secs(1));
    update();
    all_offered(&mut app, "Update 2 Agents on 2 Computers");
    // It is so for good, not only until the window looks at its list again.
    std::thread::sleep(Duration::from_secs(1));
    assert!(line(&mut app, "button agents-update-all ").ends_with(" | Update 2 Agents on 2 Computers"), "{}", app.scene());
}

/// The same from Search, whose command says what the button does and leads
/// to the page, which tells how it goes.
#[test]
fn search_updates_all_that_is_behind_and_leads_to_the_page_that_tells_it() {
    let host = Client::new();
    codex(&host.0, "0.178.0", "0.179.0");
    pi_by_npm(&host.0, "1.9.0", "1.10.0");
    hold_updates(&host);
    let mut app = window(&host);
    app.ask("focus in");
    bar_says(&mut app, Some((2, "Codex 0.178.0 → 0.179.0, Pi 1.9.0 → 1.10.0")));
    let found = |app: &mut App, typed: &str| {
        app.ask("go-to-terminal");
        see(app, "\nsearch everything ");
        app.ask(&format!("commit {typed}"));
        std::thread::sleep(Duration::from_millis(300));
        app.picks().into_iter().filter(|row| row.contains("Update 2 Agents")).collect::<Vec<_>>()
    };
    assert_eq!(found(&mut app, "update agents"), ["*Update 2 Agents | Codex, Pi"], "{}", app.scene());
    press(&mut app, RETURN, 0, ["\r"; 3]);
    see(&mut app, "\nagents page ");
    goes_so(&mut app, "local.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    // Nothing more to offer while they go on.
    assert!(found(&mut app, "update agents").is_empty(), "{}", app.scene());
    let_them_go(&host);
    until(|| updates(&host.0).len() == 1 && updates_of_pi(&host).len() == 1);
}

/// `moonship agents update --all --everywhere`: a line for each as it
/// goes, by the name of its computer.
#[test]
fn the_command_updates_every_connected_computer_and_says_a_line_for_each_as_it_goes() {
    let pair = Pair::new();
    codex(&pair.here.0, "0.178.0", "0.179.0");
    pi_by_npm(&pair.there.0, "1.9.0", "1.10.0");
    pair.here.ok(&["bridge", "add", "attic", "dev@attic"]);
    hold_updates(&pair.here);
    hold_updates(&pair.there);
    let mut command = pair.here.command(&["agents", "update", "--all", "--everywhere"]);
    let path = format!("{}:/usr/bin:/bin", pair.here.0.display());
    let child = guarded(&mut command).env("PATH", path).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
    until(|| updates(&pair.here.0).len() == 1 && updates_of_pi(&pair.there).len() == 1);
    std::thread::sleep(Duration::from_millis(1200));
    let_them_go(&pair.here);
    let_them_go(&pair.there);
    let out = child.wait_with_output().unwrap();
    let mut said: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().map(str::to_owned).collect();
    said.sort();
    let mut wanted = [format!("{HERE}: Codex 0.178.0 → 0.179.0: updating…"), format!("{HERE}: Codex is updated to 0.179.0"), "studio: Pi 1.9.0 → 1.10.0: updating…".into(), "studio: Pi is updated to 1.10.0".into()];
    wanted.sort();
    assert_eq!(said, wanted, "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "attic is not connected and is left out.\n");
    assert!(out.status.success());
}

#[test]
fn the_command_leaves_an_earlier_computer_out_of_all_and_says_how_to_update_it() {
    let pair = Pair::earlier("0.42");
    codex(&pair.here.0, "0.178.0", "0.179.0");
    codex(&pair.there.0, "0.178.0", "0.179.0");
    let mut command = pair.here.command(&["agents", "update", "--all", "--everywhere"]);
    let out = guarded(&mut command).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
    let (said, refused) = (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned());
    assert!(said.contains(&format!("{HERE}: Codex is updated to 0.179.0\n")), "{said}{refused}");
    assert!(refused.contains("studio has an older Moonship, which updates its agents in a Terminal and is left out. Update it first: moonship bridge install studio\n"), "{refused}");
    assert!(!out.status.success() && updates(&pair.there.0).is_empty());
}
