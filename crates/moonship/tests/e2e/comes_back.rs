//! What comes back after a restart (ADR-0093): every tab, each once, whatever
//! ended, could not be read or was away in between.

use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;

fn saved_pair() -> Moonship {
    let ms = Moonship::new();
    let a = ms.open(&["cat"]);
    let b = ms.open(&["cat"]);
    ms.ok(&["join", &a, &b, "left"]);
    ms.ok(&["rename", &b, "second pane"]);
    ms.ok(&["layout"]);
    ms.reboot();
    ms
}

#[test]
fn two_restarts_without_opening_a_window_keep_the_waiting_tabs() {
    let ms = saved_pair();
    let path = ms.dir.join("state/restore");
    let before = fs::read(&path).unwrap();
    let bridge = ms.command(&["bridge", "serve"]).stdin(Stdio::null()).output().unwrap();
    assert!(!bridge.stdout.is_empty());
    assert_eq!(ms.ok(&["layout"]), "");
    ms.crash_core();
    assert_eq!(ms.ok(&["layout"]), "");
    ms.reboot();
    assert_eq!(fs::read(path).unwrap(), before);
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
}

#[test]
fn tabs_opened_before_restore_survive_a_second_restart_too() {
    let ms = saved_pair();
    let id = ms.open(&["cat"]);
    ms.ok(&["rename", &id, "new since boot"]);
    ms.ok(&["layout"]);
    ms.reboot();
    let restored = ms.ok(&["restore"]);
    assert_eq!(restored.lines().count(), 3, "{}", ms.ok(&["layout"]));
}

/// Two computers can have one home, and neither sees what runs on the other. With
/// every connection of a window each brought back what was open on the other,
/// and the copies the next time: two agents in one conversation, then four.
#[test]
fn what_another_computer_with_this_home_opens_is_not_brought_back_here() {
    let ms = Moonship::new();
    let path = ms.dir.join("state/restore");
    // As the Core there writes it: no process here has the number of its Keeper.
    let writes_there = |id: &str, name: &str| {
        ms.ok(&["rename", id, name]);
        let of = |bytes: &[u8]| bytes.windows(name.len()).any(|word| word == name.as_bytes());
        assert!(comes(|| fs::read(&path).is_ok_and(|held| of(&held))));
        let mut held = fs::read(&path).unwrap();
        held[5..9].copy_from_slice(&i32::MAX.to_le_bytes());
        fs::write(ms.dir.join("there"), &held).unwrap();
        fs::rename(ms.dir.join("there"), &path).unwrap();
    };
    let first = ms.open(&["cat"]);
    writes_there(&first, "the first there");
    assert_eq!(ms.ok(&["restore"]), "", "it was opened there once this one had begun");
    // What is there as one begins may be of before, and comes back once.
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 1);
    let second = ms.open(&["cat"]);
    for name in ["the second there", "the second there once more"] {
        writes_there(&second, name);
        assert_eq!(ms.ok(&["restore"]), "", "{name}");
    }
    assert_eq!(ms.ok(&["layout"]).lines().count(), 2);
}

#[test]
fn a_temporarily_unreadable_layout_survives_startup() {
    let ms = saved_pair();
    let path = ms.dir.join("state/restore");
    let old = fs::read(&path).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    assert!(fs::read(&path).is_err());
    ms.ok(&["layout"]);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let now = fs::read(&path).unwrap();
    let restored = ms.ok(&["restore"]);
    assert_eq!(restored.lines().count(), 2, "restore went from {} to {} bytes", old.len(), now.len());
}

#[test]
fn one_bad_item_does_not_replace_a_good_flushed_copy() {
    let ms = saved_pair();
    let path = ms.dir.join("state/restore");
    let backup = ms.dir.join("state/restore.flushed");
    let mut bytes = fs::read(&path).unwrap();
    fs::write(ms.dir.join("good"), &bytes).unwrap();
    fs::rename(ms.dir.join("good"), &backup).unwrap();
    let at = bytes.windows(11).position(|word| word == b"second pane").unwrap();
    bytes[at] = b'\n';
    fs::write(&path, &bytes).unwrap();
    let restored = ms.ok(&["restore"]);
    let overwritten = comes(|| fs::read(&backup).ok() == fs::read(&path).ok() && fs::read(&path).unwrap() != bytes);
    assert_eq!(restored.lines().count(), 2, "both copies replaced: {overwritten}, {} bytes left", fs::metadata(path).unwrap().len());
}

/// A disk can have the length of a file before it has all that is in it: the
/// power went, and of the last file of the tabs only its beginning is there. A
/// Core puts what it finds on the disk as it begins, before anybody asks for the
/// tabs: never in the place of what was there for sure.
#[test]
fn a_file_of_the_tabs_of_which_only_the_beginning_is_there_costs_no_tab_and_no_name() {
    let ms = saved_pair();
    let (path, flushed) = (ms.dir.join("state/restore"), ms.dir.join("state/restore.flushed"));
    for part in [0, 2, 5, 7] {
        ms.ok(&["restore"]);
        let whole = || fs::read(&path).unwrap_or_default();
        assert!(comes(|| whole().windows(11).any(|word| word == b"second pane") && fs::read(&flushed).is_ok_and(|flushed| flushed == whole())));
        ms.reboot();
        let mut left = whole();
        let at = 5 + (left.len() - 5) * part / 8;
        left[at..].fill(0);
        fs::remove_file(&path).unwrap();
        fs::write(&path, &left).unwrap();
        ms.ok(&["layout"]);
        // Longer than it takes to put there what it finds.
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(ms.ok(&["restore"]).lines().count(), 2, "{at} of {} bytes", left.len());
        let stands = with_names(&ms);
        assert!(stands.starts_with("split ") && stands.contains("second pane"), "{at} of {} bytes: {stands}", left.len());
    }
}

/// The file of the last Keeper tells nothing any more, and tabs of the one before
/// that wait yet. They come back, and what is put aside then is the damaged file,
/// not the new one, which has them from then on.
#[test]
fn what_is_put_aside_as_damaged_is_never_the_file_of_the_tabs_that_came_back() {
    let ms = saved_pair();
    ms.open(&["cat"]);
    ms.ok(&["layout"]);
    ms.reboot();
    let state = ms.dir.join("state");
    for name in ["restore", "restore.flushed"] {
        let _ = fs::remove_file(state.join(name));
        fs::write(state.join(name), "nothing of Moonship's at all").unwrap();
    }
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
    assert!(ms.ok(&["list", "notifications"]).contains("Tabs of before are lost"), "{}", ms.ok(&["list", "notifications"]));
    assert_eq!(fs::read(state.join("restore.aside-1")).unwrap(), b"nothing of Moonship's at all");
    assert!(comes(|| !state.join("restore.waits").exists()), "{:?}", fs::read_dir(state.join("restore.waits")).map(|all| all.flatten().map(|one| one.path()).collect::<Vec<_>>()));
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
    assert!(with_names(&ms).contains("second pane"));
}

/// The file itself is gone, empty or damaged while its Terminals run: the next
/// Core writes it once more, and a restart after that costs none of them. Where
/// it is gone as the computer starts, what was flushed last is there.
#[test]
fn a_file_of_the_tabs_that_is_gone_is_written_again_and_costs_no_tab() {
    let ms = Moonship::new();
    let (a, b) = (ms.open(&["cat"]), ms.open(&["cat"]));
    ms.ok(&["join", &a, &b, "left"]);
    let (path, flushed) = (ms.dir.join("state/restore"), ms.dir.join("state/restore.flushed"));
    let same = || fs::read(&path).is_ok_and(|now| fs::read(&flushed).is_ok_and(|then| now == then && !now.is_empty()));
    ms.ok(&["layout"]);
    assert!(comes(same));
    let before = fs::read(&path).unwrap();
    for left in [None, Some(&b""[..]), Some(&before[..before.len() / 2]), Some(&[0; 200][..])] {
        fs::remove_file(&path).unwrap();
        if let Some(left) = left {
            fs::write(&path, left).unwrap();
        }
        ms.crash_core();
        assert!(comes(|| fs::read(&path).is_ok_and(|now| now == before)), "{left:?}");
    }
    assert!(comes(same));
    ms.reboot();
    fs::remove_file(&path).unwrap();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
    assert_eq!(ms.ok(&["layout"]).lines().filter(|line| line.starts_with("split ")).count(), 1);
}

/// A person closes their last tab and restarts within the second. What was flushed
/// last has it yet, and the next Keeper has a notification and no tab: for that
/// the file goes aside that alone says the tab is closed, and the Core may end then.
#[test]
fn a_last_tab_closed_in_the_second_before_a_restart_stays_closed() {
    let ms = Moonship::new();
    let state = ms.dir.join("state");
    let [file, flushed, waits] = ["restore", "restore.flushed", "restore.waits"].map(|name| state.join(name));
    let id = ms.open(&["cat"]);
    ms.ok(&["layout"]);
    let open = fs::read(&file).unwrap();
    ms.ok(&["close", &id]);
    ms.ok(&["layout"]);
    ms.reboot();
    let closed = fs::read(&file).unwrap();
    ms.ok(&["list", "notify", "tasks", "Nightly tests ran"]);
    assert!(comes(|| state.join("notifications").exists() && !waits.exists() && fs::read(&file).is_ok_and(|own| own != closed)));
    ms.reboot();
    // As it ends once the file has gone aside and nothing else has happened.
    let pid = u32::from_le_bytes(*closed[5..].first_chunk().unwrap());
    let started = u64::from_le_bytes(*closed[9..].first_chunk().unwrap());
    let folder = waits.join(format!("{started:020}-{pid}"));
    fs::create_dir_all(&folder).unwrap();
    fs::remove_file(&file).unwrap();
    fs::remove_file(&flushed).unwrap();
    for (at, says) in [(folder.join("restore"), &closed), (folder.join("restore.flushed"), &open), (flushed, &open)] {
        fs::write(at, says).unwrap();
    }
    assert_eq!(ms.ok(&["restore"]), "");
    assert!(comes(|| !waits.exists()));
    assert_eq!((ms.ok(&["restore"]), ms.ok(&["layout"])), (String::new(), String::new()));
}

#[test]
fn every_accepted_split_can_come_back_after_a_restart() {
    let ms = Moonship::new();
    let a = ms.open(&["cat"]);
    for n in 0..65 {
        let b = ms.open(&["cat"]);
        let out = ms.run(&["join", &b, &a, if n % 2 == 0 { "right" } else { "down" }]);
        if !out.status.success() {
            assert_eq!(n, 64, "{}", String::from_utf8_lossy(&out.stderr));
            break;
        }
    }
    let before = ms.run(&["layout"]);
    let path = ms.dir.join("state/restore");
    let size = fs::metadata(&path).unwrap().len();
    ms.reboot();
    let restored = ms.ok(&["restore"]);
    let after = ms.ok(&["layout"]);
    assert_eq!(restored.lines().count(), 66, "before {:?}, after {after}, restore went from {size} to {} bytes", String::from_utf8_lossy(&before.stderr), fs::metadata(path).unwrap().len());
}

fn rename(id: &str, name: &str) -> Vec<u8> {
    let body = [&[29u8][..], &id.parse::<u32>().unwrap().to_le_bytes(), &(name.len() as u32).to_le_bytes(), name.as_bytes()].concat();
    [&(body.len() as u32).to_le_bytes()[..], &body].concat()
}

const SHUTDOWN: &[u8] = &[1, 0, 0, 0, 3];

fn connected(ms: &Moonship) -> std::os::unix::net::UnixStream {
    let socket = std::os::unix::net::UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
    socket.set_read_timeout(Some(PATIENCE)).unwrap();
    socket
}

#[test]
fn orderly_shutdown_keeps_the_last_acknowledged_name() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.ok(&["layout"]);
    let mut client = connected(&ms);
    client.write_all(&[rename(&id, "last edit").as_slice(), SHUTDOWN].concat()).unwrap();
    assert_eq!(read_frame(&mut client).0, 3);
    assert_eq!(read_frame(&mut client).0, 3);
    assert!(comes(|| !ms.dir.join("run/keeper.pid").exists()));
    let restored = ms.ok(&["restore"]);
    assert!(facts_line(&ms, restored.trim()).contains("last edit"));
}

#[test]
fn a_mute_waiting_for_restore_survives_a_list_write_and_a_core_crash() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.ok(&["list", "mute", &id, "on"]);
    ms.ok(&["handoff"]);
    assert!(ms.ok(&["list", "rows"]).contains(&format!(r#""muted":["{id}"]"#)));
    ms.reboot();
    let new = ms.open(&["cat"]);
    ms.ok(&["list", "mute", &new, "on"]);
    ms.ok(&["handoff"]);
    ms.crash_core();
    let restored = ms.ok(&["restore"]);
    let old = restored.trim();
    assert_ne!(old, new);
    let rows = ms.ok(&["list", "rows"]);
    assert!(rows.contains(&format!(r#""muted":["{new}","{old}"]"#)), "{rows}");
}

/// What was put away before cannot be read, and so nothing is written in its
/// place: the tabs are kept as they are now all the same.
#[test]
fn tabs_that_came_back_are_kept_as_they_are_though_what_was_put_away_does_not_read() {
    let ms = saved_pair();
    let (path, list) = (ms.dir.join("state/restore"), ms.dir.join("state/list"));
    let barred = barred::bar(&list);
    let back = ms.ok(&["restore"]);
    let id = back.lines().next().unwrap();
    ms.ok(&["rename", id, "named since"]);
    assert!(comes(|| fs::read(&path).is_ok_and(|bytes| bytes.windows(11).any(|part| part == b"named since"))));
    assert!(fs::read(&list).is_err());
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
    let back = ms.ok(&["layout"]);
    let named = |id: &str| facts_line(&ms, id).starts_with(&format!("terminal {id}\tnamed since\t"));
    assert!(["1", "2"].into_iter().any(named), "{back}");
    barred.open();
}

#[test]
fn a_sleeping_tab_still_belongs_to_the_next_core_before_its_record_can_be_rewritten() {
    let ms = asleep::person();
    let agent = asleep::Claude::begins(&ms, &[]);
    agent.falls_asleep();
    ms.reboot();
    let folder = ms.dir.join("state/asleep");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o500)).unwrap();
    let restored = ms.ok(&["restore"]);
    let id = restored.trim();
    assert_eq!(asleep::state(&ms, id)[0], "asleep");
    ms.crash_core();
    let after = ms.ok(&["layout"]);
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(asleep::state(&ms, id)[0], "asleep", "layout {after:?}, files {:?}", asleep::files(&ms));
}

#[test]
fn long_options_of_many_agents_come_back() {
    let ms = Moonship::with_agents();
    let path = ms.dir.join("state/restore");
    ms.open(&["cat"]);
    let options = format!("--append-system-prompt {}", "a".repeat(32 * 1024));
    for _ in 0..32 {
        ms.open(&["agent:claude", "--arguments", &options]);
    }
    ms.ok(&["layout"]);
    let size = fs::metadata(&path).unwrap().len();
    ms.reboot();
    let restored = ms.ok(&["restore"]);
    assert_eq!(restored.lines().count(), 33, "restore went from {size} to {} bytes", fs::metadata(path).unwrap().len());
}

#[test]
fn another_core_keeps_the_conversation_until_the_resumed_agent_reports() {
    before_report(false);
}

#[test]
fn handoff_keeps_the_conversation_until_the_resumed_agent_reports() {
    before_report(true);
}

fn before_report(handoff: bool) {
    let ms = Moonship::with_agents();
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|line| line.starts_with("reported")));
    ms.reboot();
    // This start takes a while before the first report.
    write_program(&ms.dir.join("bin/claude"), b"#!/bin/sh\necho starting \"$@\"\nread line\n");
    let id = ms.ok(&["restore"]);
    ms.wait_for_screen(id.trim(), |rows| rows.join(" ").contains(CONVERSATION));
    let kept = || fs::read(ms.dir.join("state/restore")).unwrap().windows(CONVERSATION.len()).any(|s| s == CONVERSATION.as_bytes());
    assert!(kept());
    if handoff {
        ms.ok(&["handoff"]);
    } else {
        ms.crash_core();
    }
    ms.ok(&["layout"]);
    let after = kept();
    write_program(&ms.dir.join("bin/claude"), AGENT.as_bytes());
    let next = after_reboot(&ms);
    assert!(next[0].contains(CONVERSATION), "still on disk after change of Core: {after}, next boot: {next:?}");
}

/// As where a program that runs wild has every Terminal of the computer open, or a
/// person more tabs than it has. A shell for which none opened stood there as a tab
/// that is over, and was nowhere any more once the Core began anew.
#[test]
fn tabs_that_the_computer_has_no_terminal_for_wait_until_it_has() {
    let ms = Moonship::with_agents();
    let (first, second, third) = (ms.open(&["cat"]), ms.open(&["cat"]), ms.open(&["cat"]));
    ms.ok(&["join", &first, &second, "left"]);
    for (id, name) in [(&first, "the first"), (&second, "beside it"), (&third, "the last")] {
        ms.ok(&["rename", id, name]);
    }
    let agent = ms.open(&["claude"]);
    ms.wait_for_screen(&agent, |rows| rows.iter().any(|line| line.starts_with("reported")));
    assert!(comes(|| [CONVERSATION, "the last"].iter().all(|word| kept_of(&ms).contains(word))));
    ms.reboot();
    let out = ms.command(&["restore"]).env("MOONSHIP_TEST_TERMINALS", "1").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // The agent sleeps in its place and says why, and the two others wait.
    let told = || ms.ok(&["list", "notifications", "--json"]);
    let one_is_back = || {
        let all = ms.ok(&["layout"]);
        assert!(comes(|| ms.ok(&["layout"]).matches("tab ").count() == 2 && told().contains("2 tabs are not back yet")), "{all}{}", told());
        assert!(told().contains("This computer has no Terminal left to give") && told().matches("not back yet").count() == 1, "{}", told());
    };
    one_is_back();
    // One that is opened now says so too, in words.
    let none = ms.open(&["cat"]);
    ms.wait_for_screen(&none, |rows| rows.concat().contains("moonship: This computer has no Terminal left to give"));
    ms.ok(&["close", &none]);
    let sleeps = ms.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).any(|id| asleep::state(&ms, id)[0] == "asleep");
    assert!(sleeps && kept_of(&ms).contains("the first") && !kept_of(&ms).contains("the last"), "{}", ms.ok(&["layout"]));
    ms.crash_core();
    one_is_back();
    // It is asked again and there is none still.
    ms.ok(&["restore"]);
    one_is_back();
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 4, "{}", ms.ok(&["layout"]));
    assert!(comes(|| ["the first", "beside it", "the last", CONVERSATION].iter().all(|name| kept_of(&ms).contains(name))), "{}", ms.ok(&["layout"]));
    assert!(comes(|| !told().contains("not back yet") && fs::read_dir(ms.dir.join("state/restore.waits")).map_or(true, |all| all.count() == 0)), "{}", told());
}

/// The row of one that is refused leaves the list with what was put away of it.
/// Those that came waited for that to be written, five seconds long, and what a
/// person did to them until then was gone with the power.
#[test]
fn what_came_back_is_kept_at_once_also_where_one_was_refused_that_was_put_away() {
    let ms = Moonship::with_agents();
    for name in ["the first", "put away"] {
        let id = ms.open(&["cat"]);
        ms.ok(&["rename", &id, name]);
        if name == "put away" {
            ms.ok(&["list", "snooze", &id, "+36000"]);
        }
    }
    assert!(comes(|| kept_of(&ms).contains("put away")));
    // What was put away in the last second is written as another Core takes over.
    ms.ok(&["handoff"]);
    ms.reboot();
    assert!(ms.command(&["layout"]).env("MOONSHIP_TEST_TERMINALS", "1").output().unwrap().status.success());
    ms.ok(&["restore"]);
    assert!(comes(|| ms.ok(&["list", "notifications", "--json"]).contains("1 tab is not back yet")));
    // It is told in the turn in which the others are taken.
    assert!(kept_of(&ms).contains("the first"), "{}", with_names(&ms));
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2, "{}", with_names(&ms));
    assert!(ms.ok(&["list", "rows"]).contains(r#""put":"snoozed""#), "{}", ms.ok(&["list", "rows"]));
}

/// Right after the start of a computer, where much begins at once: the window shows
/// the tabs before the Keeper has opened all of them, and a person closes one. It
/// came back with the next start where there was no Terminal for it, or the Core
/// ended before the last of them was there.
#[test]
fn a_tab_that_is_closed_as_it_comes_back_stays_closed() {
    for falls in [false, true] {
        let ms = Moonship::with_agents();
        for name in ["the first", "closed", "the last"] {
            let id = ms.open(&["cat"]);
            ms.ok(&["rename", &id, name]);
        }
        assert!(comes(|| kept_of(&ms).contains("the last")));
        ms.reboot();
        let most = if falls { "9" } else { "1" };
        assert!(ms.command(&["layout"]).env("MOONSHIP_TEST_TERMINALS", most).output().unwrap().status.success());
        let keeper = fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
        let signal = |signal: &str| assert!(Command::new("kill").args([signal, keeper.trim()]).status().unwrap().success());
        signal("-STOP");
        let ids = ms.ok(&["restore"]);
        ms.ok(&["close", ids.lines().nth(1).unwrap()]);
        let told = || ms.ok(&["list", "notifications", "--json"]);
        if falls {
            let core = ms.core_pid();
            assert!(Command::new("kill").args(["-9", core.trim()]).status().unwrap().success());
            signal("-CONT");
            assert!(comes(|| ms.core_pid() != core));
            assert_eq!(ms.ok(&["restore"]), "", "{}", with_names(&ms));
        } else {
            signal("-CONT");
            assert!(comes(|| told().contains("not back yet")));
            assert!(told().contains("1 tab is not back yet"), "{}", told());
        }
        ms.reboot();
        assert_eq!(ms.ok(&["restore"]).lines().count(), 2, "{}", with_names(&ms));
        assert!(!with_names(&ms).contains("closed"), "{}", with_names(&ms));
        assert!(comes(|| fs::read_dir(ms.dir.join("state/restore.waits")).map_or(true, |all| all.count() == 0)));
    }
}

/// As from a phone, before a window asks for the tabs: the conversation is open
/// by then, and a second agent in it would write into the words of the first.
#[test]
fn a_conversation_that_was_opened_again_by_hand_is_not_opened_once_more() {
    let ms = Moonship::with_agents();
    let agents = |name: &str| ms.ok(&["status"]).lines().filter(|line| line.contains(name)).count();
    let shell = ms.open(&["cat"]);
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|line| line.starts_with("reported")));
    ms.ok(&["rename", &shell, "beside it"]);
    assert!(comes(|| [CONVERSATION, "beside it"].iter().all(|word| kept_of(&ms).contains(word))));
    ms.reboot();
    let again = ms.open(&["claude", "--resume", CONVERSATION]);
    ms.wait_for_screen(&again, |rows| rows.iter().any(|line| line.starts_with("reported")));
    assert_eq!(ms.ok(&["restore"]).lines().count(), 1, "the shell alone: {}", ms.ok(&["layout"]));
    assert_eq!((ms.ok(&["layout"]).matches("tab ").count(), ms.ok(&["restore"]).as_str()), (2, ""), "{}", agents("claude"));
    // Nothing of the session before waits any more, and both come back.
    assert!(comes(|| fs::read_dir(ms.dir.join("state/restore.waits")).map_or(true, |all| all.count() == 0)));
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2, "{}", ms.ok(&["layout"]));
}

/// It was opened by hand, and ended there a moment before: it is open nowhere, and
/// the tab it had before is the only one that has it.
#[test]
fn a_conversation_that_was_opened_by_hand_and_is_over_there_comes_back() {
    let ms = Moonship::with_agents();
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|line| line.starts_with("reported")));
    assert!(comes(|| kept_of(&ms).contains(CONVERSATION)));
    ms.reboot();
    let shell = ms.open(&["sh", "-i"]);
    ms.ok(&["write", &shell, &format!("claude --resume {CONVERSATION}\r")]);
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|line| line.starts_with("reported")));
    assert!(comes(|| kept_of(&ms).contains(CONVERSATION)));
    ms.ok(&["write", &shell, "\recho it is over\r"]);
    ms.wait_for_screen(&shell, |rows| rows.contains(&"it is over"));
    assert_eq!(ms.ok(&["restore"]).lines().count(), 1, "{}", ms.ok(&["layout"]));
}

/// Typed at a prompt before the restart, and resumed since as the person has the
/// agent set up, or the other way round: of one account it is one conversation,
/// whatever its profile is called. Of two accounts that have one by the same name,
/// as where a person took a copy of it along, it is two, also where the other
/// account is known by a variable alone.
#[test]
fn a_conversation_is_known_by_its_account_whichever_profile_opened_it() {
    const ONE_HAS_IT: &str = "3d0c9e52-7a41-4f6b-9b1e-5c2d8e7f6a10";
    let ms = Moonship::with_agents();
    let homes = ["home/.claude", "home/work"].map(|home| ms.dir.join(home));
    for (home, id) in [(&homes[0], CONVERSATION), (&homes[1], CONVERSATION), (&homes[1], ONE_HAS_IT)] {
        let at = ms.dir.display().to_string();
        let folder = home.join("projects").join(at.replace(|letter: char| !letter.is_ascii_alphanumeric(), "-"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{id}.jsonl")), format!(r#"{{"type":"user","uuid":"u1","timestamp":"2026-12-17T10:00:00.000Z","cwd":{at:?},"sessionId":"{id}","message":{{"role":"user","content":"Hello"}}}}"#) + "\n").unwrap();
    }
    let file = ms.dir.join("config/profiles");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, format!("[claude]\nenvironment = NOTE=mine\n\n[claude@work]\nhome = {}\n", homes[1].display())).unwrap();
    write_program(&ms.dir.join("bin/claude"), PROFILED.as_bytes());
    /// As a person opens it: through a profile, or at the prompt of a shell, as it
    /// is or with the other account's folder in a variable.
    #[derive(Clone, Copy, Debug)]
    enum By {
        Profile(&'static str),
        Prompt,
        Variable,
    }
    let opens = |by: By, id: &str| {
        let shell = match by {
            By::Profile(profile) => ms.open(&[profile, "--resume", id]),
            By::Prompt | By::Variable => {
                let shell = ms.open(&["sh", "-i"]);
                let there = if matches!(by, By::Variable) { format!("CLAUDE_CONFIG_DIR={} ", homes[1].display()) } else { String::new() };
                ms.ok(&["write", &shell, &format!("{there}claude --resume {id}\r")]);
                shell
            }
        };
        ms.wait_for_screen(&shell, |rows| rows.iter().any(|line| line.starts_with("reported")));
    };
    let mut wrong = Vec::new();
    for (before, since, id, wanted) in [
        (By::Prompt, By::Profile("claude"), CONVERSATION, 0),
        (By::Profile("claude"), By::Prompt, CONVERSATION, 0),
        (By::Profile("claude@work"), By::Variable, CONVERSATION, 0),
        (By::Prompt, By::Profile("claude@work"), CONVERSATION, 1),
        (By::Prompt, By::Variable, CONVERSATION, 1),
        // The person's shell says where it is, each time.
        (By::Variable, By::Variable, ONE_HAS_IT, 0),
    ] {
        // A Mac tells nobody the variables of a program of its own, as the shell
        // is that plays the agent here. Those of the agents it tells.
        if cfg!(target_os = "macos") && matches!(since, By::Variable) {
            continue;
        }
        opens(before, id);
        assert!(comes(|| kept_of(&ms).contains(id)));
        ms.reboot();
        opens(since, id);
        let came = ms.ok(&["restore"]).lines().count();
        if came != wanted {
            wrong.push(format!("{before:?}, since {since:?}: {came} of {wanted}"));
        }
        for tab in ms.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")) {
            ms.ok(&["close", tab]);
        }
        assert!(comes(|| !kept_of(&ms).contains(id)));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The Core of a Keeper that was just ended takes lines for a moment still, and
/// lets go of each. Whoever asks for the tabs then asks again until the next one
/// has them.
#[test]
fn the_tabs_come_back_where_one_that_ends_lets_go_of_who_asks_for_them() {
    let ms = Moonship::with_agents();
    ms.open(&["claude"]);
    assert!(comes(|| kept_of(&ms).contains(CONVERSATION)));
    ms.reboot();
    let at = ms.dir.join("run/core.sock");
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::set_permissions(at.parent().unwrap(), fs::Permissions::from_mode(0o700)).unwrap();
    let ends = UnixListener::bind(&at).unwrap();
    ends.set_nonblocking(true).unwrap();
    let asked = std::thread::scope(|scope| {
        let asks = scope.spawn(|| ms.run(&["restore"]));
        let mut let_go = 0;
        comes(|| {
            let_go += usize::from(ends.accept().is_ok());
            let_go == 3 || asks.is_finished()
        });
        fs::remove_file(&at).unwrap();
        drop(ends);
        asks.join().unwrap()
    });
    assert!(asked.status.success(), "{asked:?}");
    assert_eq!(String::from_utf8_lossy(&asked.stdout).lines().count(), 1, "{}", ms.ok(&["layout"]));
}

/// What the file of the tabs says now.
fn kept_of(ms: &Moonship) -> String {
    String::from_utf8_lossy(&fs::read(ms.dir.join("state/restore")).unwrap_or_default()).into_owned()
}

#[test]
fn a_conversation_whose_profile_is_gone_goes_on_in_no_other_account() {
    let ms = Moonship::with_agents();
    let file = ms.dir.join("config/profiles");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, format!("[claude@other]\nhome = {}/private\n", ms.dir.display())).unwrap();
    write_program(&ms.dir.join("bin/claude"), PROFILED.as_bytes());
    let id = ms.open(&["claude@other"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|line| line.starts_with("reported")));
    ms.reboot();
    fs::remove_file(file).unwrap();
    let log = || fs::read_to_string(ms.dir.join("home/ran")).unwrap();
    let before = log();
    assert!(before.contains("profile=claude@other"));
    let id = ms.ok(&["restore"]);
    // It sleeps in its place and says why, and Return starts it through none
    // but its own profile.
    let stands = || asleep::state(&ms, id.trim());
    let gone = || { let [status, _, says] = stands(); status == "asleep" && says == "It did not wake: Its profile claude@other was removed." };
    assert!(comes(gone), "{:?}", stands());
    ms.ok(&["wake", id.trim()]);
    assert!(comes(gone), "{:?}", stands());
    let layout = ms.ok(&["layout"]);
    let tabs: Vec<&str> = layout.lines().filter(|line| line.starts_with("tab ") || line.starts_with("split ")).collect();
    assert_eq!((log(), tabs), (before, vec![format!("tab {}", id.trim()).as_str()]));
}

/// The harness can build this release from the local tag, as in the other
/// previous_version tests, or take it from target/previous/moonship-v0.50.2.
#[test]
#[ignore = "builds an older release from local history"]
fn mixed_keepers_keep_a_split_and_name_in_both_directions() {
    let older = fs::read(version_at("v0.50.2")).unwrap();
    for upgrade in [true, false] {
        let ms = Moonship::new();
        if upgrade { ms.install(&older); }
        let a = ms.open(&["cat"]);
        let b = ms.open(&["cat"]);
        ms.ok(&["join", &a, &b, "left"]);
        ms.ok(&["rename", &b, "second"]);
        let layout = ms.ok(&["layout"]);
        let keeper = fs::read(ms.dir.join("run/keeper.pid")).unwrap();
        if upgrade { ms.install_update(); } else { ms.install(&older); }
        ms.crash_core();
        assert_eq!(ms.ok(&["layout"]), layout);
        assert!(facts_line(&ms, &b).contains("second"));
        assert_eq!(fs::read(ms.dir.join("run/keeper.pid")).unwrap(), keeper);
        ms.ok(&["handoff"]);
        ms.crash_core();
        assert_eq!(ms.ok(&["layout"]), layout);
    }
}

#[test]
#[ignore = "builds an older release from local history"]
fn a_version_of_before_keeps_the_splits_while_a_signal_waits() {
    downgrade(false);
}

#[test]
#[ignore = "builds an older release from local history"]
fn a_handoff_to_a_version_of_before_checks_it_while_a_signal_waits() {
    downgrade(true);
}

fn downgrade(handoff: bool) {
    let ms = Moonship::with_agents();
    let older = fs::read(version_at("v0.61.1")).unwrap();
    let a = ms.open(&["cat"]);
    let b = ms.open(&["cat"]);
    ms.ok(&["join", &a, &b, "left"]);
    ms.ok(&["rename", &b, "second"]);
    let signal = ms.open(&["sh", "-c", "moonship signal open check --says 'Check the page' && echo requested; read x"]);
    ms.wait_for_screen(&signal, |rows| rows.contains(&"requested"));
    let before = ms.ok(&["layout"]);
    assert!(facts_line(&ms, &b).starts_with(&format!("terminal {b}\tsecond\t")));
    ms.install(&older);
    if handoff {
        // A refusal is fine if the previous Core goes on with all tabs.
        let reply = ms.run(&["handoff"]);
        eprintln!("handoff: {:?}, {}", reply.status, String::from_utf8_lossy(&reply.stderr));
    } else {
        ms.crash_core();
    }
    let after = ms.ok(&["layout"]);
    assert_eq!(after, before, "second tab: {}", facts_line(&ms, &b));
    assert!(facts_line(&ms, &b).starts_with(&format!("terminal {b}\tsecond\t")));
}

/// Three tabs of before, two of them in a Split, of which Moonship gave the last
/// one up, as its Core ended twice as it opened that.
fn one_given_up() -> Moonship {
    let ms = saved_pair();
    ms.ok(&["restore"]);
    let last = ms.open(&["cat"]);
    ms.ok(&["rename", &last, "the last one"]);
    ms.ok(&["layout"]);
    ms.reboot();
    let fall = ms.dir.join("fall");
    for _ in 0..2 {
        // Once what it puts on the disk as it begins is there, its next steps
        // are one for each tab that it opens.
        ms.ok(&["layout"]);
        std::thread::sleep(Duration::from_millis(2500));
        fs::write(&fall, "core 3 end").unwrap();
        ms.command(&["restore"]).env("MOONSHIP_TEST_ASKS_ONCE", "1").output().unwrap();
        assert!(comes(|| !fall.exists()));
    }
    let said = || fs::read_to_string(ms.dir.join("run/core.log")).unwrap_or_default();
    assert_eq!(said().matches("ended by a test before it could try the next one").count(), 2, "{}", said());
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2, "{}", said());
    ms
}

/// What one Core gave up no later one tries again, whichever way it comes. After
/// the next restart it is there as if nothing had been.
#[test]
fn a_tab_that_was_given_up_is_tried_once_more_after_the_next_restart_alone() {
    let ms = one_given_up();
    for handoff in [false, true] {
        if handoff { ms.ok(&["handoff"]); } else { ms.crash_core(); }
        assert_eq!(ms.ok(&["restore"]), "", "by a handoff {handoff}");
    }
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 3);
    // Behind the others, where it was.
    let stands = with_names(&ms);
    assert!(stands.starts_with("split ") && stands.lines().nth(1).is_some_and(|line| line.starts_with("tab ")), "{stands}");
}

/// How the tabs stand, and what each is called.
fn with_names(ms: &Moonship) -> String {
    let layout = ms.ok(&["layout"]);
    // `split row(1:2,2:1)` has the share of each behind its number.
    let ids = layout.split(|c: char| !c.is_ascii_digit() && c != ':').filter_map(|each| each.split(':').next()).filter(|id| !id.is_empty());
    let named: Vec<String> = ids.map(|id| facts_line(ms, id).split('\t').nth(1).unwrap_or_default().to_owned()).collect();
    format!("{layout}{named:?}")
}

/// A person whose Moonship ended as it opened a tab goes back to the version
/// before, and comes again with a later one.
#[test]
#[ignore = "builds an older release from local history"]
fn a_version_of_before_has_the_tabs_as_they_were_though_one_was_given_up() {
    let older = fs::read(version_at("v0.61.1")).unwrap();
    let mut wrong = Vec::new();
    for handoff in [true, false] {
        let ms = one_given_up();
        let before = with_names(&ms);
        std::thread::sleep(Duration::from_millis(2500));
        ms.install(&older);
        if handoff { ms.ok(&["handoff"]); } else { ms.crash_core(); }
        let back = with_names(&ms);
        if back != before {
            wrong.push(format!("gone back, by a handoff {handoff}: {before} is {back}"));
        }
        // What that one writes says nothing of who is back.
        let id = ms.open(&["cat"]);
        ms.ok(&["rename", &id, "since"]);
        ms.ok(&["layout"]);
        ms.install_update();
        ms.ok(&["handoff"]);
        let restored = ms.ok(&["restore"]);
        if restored.lines().count() != 1 {
            wrong.push(format!("forward again: {restored:?} came back, {}", with_names(&ms)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A Keeper that was ended closes its lines one after the other, and with many
/// Terminals that takes a while. Its Core has all its tabs by then still: it
/// said that none wait, and who had asked was left without any.
#[test]
fn who_asks_for_the_tabs_as_their_keeper_ends_has_them_of_the_next_one() {
    let ms = Moonship::new();
    let (a, b) = (ms.open(&["cat"]), ms.open(&["cat"]));
    ms.ok(&["join", &a, &b, "left"]);
    ms.ok(&["layout"]);
    let keeper = fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let signal = |how: &str| assert!(Command::new("kill").args([how, keeper.trim()]).status().unwrap().success());
    // One that closes nothing for now.
    signal("-STOP");
    let asks = ms.command(&["restore"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(150));
    signal("-KILL");
    let came = asks.wait_with_output().unwrap();
    assert!(came.status.success());
    assert_eq!(String::from_utf8_lossy(&came.stdout).lines().count(), 2, "{}", ms.ok(&["layout"]));
    assert_eq!(ms.ok(&["restore"]), "");
}

#[test]
fn a_state_disk_that_appears_after_startup_still_owns_its_tabs() {
    let ms = saved_pair();
    let state = ms.dir.join("state");
    let disk = ms.dir.join("away");
    // Simulate a volume arriving over an initially empty mount point.
    fs::rename(&state, &disk).unwrap();
    ms.ok(&["layout"]);
    fs::rename(&state, ms.dir.join("underneath")).unwrap();
    fs::rename(&disk, &state).unwrap();
    let first = ms.ok(&["restore"]);
    ms.open(&["cat"]);
    ms.ok(&["layout"]);
    ms.reboot();
    let second = ms.ok(&["restore"]);
    assert_eq!(second.lines().count(), 3, "on mount: {first:?}, after the next restart: {second:?}");
}

#[test]
fn an_unreadable_sleep_record_does_not_wake_its_agent_or_delete_the_last_screen() {
    let ms = asleep::person();
    let agent = asleep::Claude::begins(&ms, &[]);
    agent.falls_asleep();
    let (files, shown) = (asleep::files(&ms), ms.ok(&["read", &agent.id]));
    assert_eq!(files.len(), 3);
    ms.reboot();
    let folder = ms.dir.join("state/asleep");
    // A sleeper from yesterday. No contents are changed.
    for name in &files {
        fs::File::open(folder.join(name)).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(86400)).unwrap();
    }
    let record = folder.join(files.iter().find(|name| name.ends_with(".sleeper")).unwrap());
    fs::set_permissions(&record, fs::Permissions::from_mode(0o000)).unwrap();
    let restored = ms.ok(&["restore"]);
    let id = restored.trim();
    assert_eq!((id, asleep::files(&ms), asleep::starts(&ms).len()), ("", files, 1));
    // It is there, asleep and with its screen, once that reads.
    fs::set_permissions(&record, fs::Permissions::from_mode(0o600)).unwrap();
    let id = ms.ok(&["restore"]);
    assert_eq!(asleep::state(&ms, id.trim())[0], "asleep");
    assert_eq!((ms.ok(&["read", id.trim()]), asleep::starts(&ms).len()), (shown, 1));
}

#[test]
fn a_name_chosen_today_equal_to_an_agent_title_survives_a_core_crash() {
    let ms = Moonship::with_agents();
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|line| line.starts_with("reported")));
    ms.ok(&["rename", &id, "Claude Code"]);
    let expected = format!("terminal {id}\tClaude Code\t");
    assert!(facts_line(&ms, &id).starts_with(&expected));
    ms.crash_core();
    let after = facts_line(&ms, &id);
    assert!(after.starts_with(&expected), "{after:?}");
}

#[test]
fn killing_both_processes_after_a_save_preserves_the_split() {
    let ms = Moonship::new();
    let a = ms.open(&["cat"]);
    let b = ms.open(&["cat"]);
    ms.ok(&["join", &a, &b, "left"]);
    let layout = ms.ok(&["layout"]);
    let keeper = fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap();
    let core = ms.core_pid();
    assert!(Command::new("kill").args(["-9", keeper.trim(), core.trim()]).status().unwrap().success());
    assert!(comes(|| !still_running(keeper.trim()) && !still_running(core.trim())));
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
    assert_eq!(ms.ok(&["layout"]), layout);
}

#[test]
fn a_crash_while_the_agent_is_leaving_keeps_one_sleeping_tab() {
    let ms = asleep::person();
    let mut agent = asleep::Claude::begins(&ms, &[]);
    fs::write(ms.dir.join("home/leaves-late"), "2").unwrap();
    agent.falls_asleep();
    assert!(still_running(&agent.pid));
    ms.crash_core();
    assert_eq!(asleep::state(&ms, &agent.id)[0], "asleep");
    assert_eq!(asleep::starts(&ms).len(), 1);
    agent.wakes(2);
}

/// A person who works on for hours while nothing of it can be written has to
/// know: after the next restart the tabs opened since would be missing. Once it
/// is written again the words are gone.
#[test]
fn a_person_is_told_while_their_tabs_cannot_be_kept_and_no_longer() {
    let ms = Moonship::new();
    let first = ms.open(&["cat"]);
    let (state, file) = (ms.dir.join("state"), ms.dir.join("state/restore"));
    assert!(comes(|| file.exists()));
    let before = fs::read(&file).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).unwrap();
    let second = ms.open(&["cat"]);
    let told = || ms.ok(&["list", "notifications", "--json"]).matches("Your tabs cannot be kept").count();
    assert_eq!(told(), 0, "told of a disk that is full for a moment");
    assert!(comes(|| told() == 1));
    assert!(ms.ok(&["list", "notifications", "--json"]).contains(&format!("Nothing can be written in {}: Permission denied", state.display())));
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(comes(|| told() == 0));
    assert_ne!(fs::read(&file).unwrap(), before);
    assert_eq!(ms.ok(&["layout"]), format!("tab {first}\ntab {second}\n"));
    ms.reboot();
    assert_eq!(ms.ok(&["restore"]).lines().count(), 2);
}

#[test]
fn an_agent_that_had_not_told_again_as_an_update_came_is_back_after_the_next_restart() {
    let ms = Moonship::with_agents();
    let first = ms.open(&["claude"]);
    ms.wait_for_screen(&first, |rows| rows.concat().contains(&format!("reported {CONVERSATION}")));
    ms.reboot();
    // Loading a long conversation. The resume command is running but the
    // agent has not yet sent another OSC 7577 report.
    write_program(&ms.dir.join("bin/claude"), b"#!/bin/sh\necho loading \"$2\"\nread line\n");
    let id = ms.ok(&["restore"]).trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.concat().contains(&format!("loading {CONVERSATION}")));
    let saved = || String::from_utf8_lossy(&fs::read(ms.dir.join("state/restore")).unwrap()).into_owned();
    let rename = |name: &str| {
        ms.ok(&["rename", &id, name]);
        let deadline = patience();
        while !saved().contains(name) {
            assert!(Instant::now() < deadline, "name was not saved");
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    rename("before update");
    assert!(saved().contains(CONVERSATION));
    ms.install_update();
    ms.ok(&["handoff"]);
    rename("after update");
    let kept = saved().contains(CONVERSATION);
    ms.reboot();
    let again = ms.ok(&["restore"]);
    ms.wait_for_screen(again.trim(), |rows| at_prompt(rows) || rows.concat().contains("loading"));
    let screen = ms.ok(&["read", again.trim()]);
    assert!(kept && screen.contains(CONVERSATION), "saved session {kept}, restored screen {screen:?}");
}

#[test]
fn a_file_that_an_update_cannot_read_for_a_moment_costs_no_tab_that_waits() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["rename", &id, "waiting for restore"]);
    // A name is written right after it was answered, and on a busy computer
    // all had ended by then.
    let named = |file: &std::path::Path| fs::read(file).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains("waiting for restore"));
    assert!(patience::comes(|| named(&ms.dir.join("state/restore"))), "the name was not saved");
    ms.reboot();
    let new = ms.open(&["sleep", "600"]);
    // The file of the Keeper before, once it is where it waits: in its first
    // place it would keep the next version from taking over (ADR-0092).
    let path = || {
        let mut waits = fs::read_dir(ms.dir.join("state/restore.waits")).ok()?.flatten().map(|folder| folder.path().join("restore"));
        waits.find(|file| named(file))
    };
    let path = patience::found(path).unwrap();
    // Make the old file unreadable only while replacing the Core. Keep the
    // directory writable and a handle to undo the fault on this inode.
    ms.install_update();
    let file = fs::File::open(&path).unwrap();
    let original = file.metadata().unwrap().permissions();
    file.set_permissions(fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(fs::read(&path).unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
    ms.ok(&["handoff"]);
    file.set_permissions(original).unwrap();
    ms.ok(&["rename", &new, "opened before restore"]);
    let restored = ms.ok(&["restore"]);
    assert_eq!(restored.lines().count(), 1, "layout: {}", ms.ok(&["layout"]));
}

#[test]
fn agents_started_with_many_words_all_come_back() {
    let ms = Moonship::with_agents();
    // A launcher gives each agent a common block of instructions. These
    // are per-start options, so Moonship saves them with every tab.
    // The usual stand-in takes its second argument for a session ID.
    // Consume the option here before reporting the actual short session.
    let agent = AGENT.replace("name=${0##*/}", "name=${0##*/}\n[ \"$1\" = --append-system-prompt ] && shift 2");
    write_program(&ms.dir.join("bin/claude"), agent.as_bytes());
    let instructions = "a".repeat(32 * 1024);
    let shell = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&shell, at_prompt);
    ms.ok(&["rename", &shell, "unrelated shell"]);
    let path = ms.dir.join("state/restore");
    for _ in 0..32 {
        let out = ms.run(&["open", "--", "agent:claude", "--", "--append-system-prompt", &instructions]);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let id = String::from_utf8(out.stdout).unwrap();
        ms.wait_for_screen(id.trim(), |rows| rows.concat().contains("reported"));
    }
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(ms.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count(), 33);
    let bytes = fs::read(path).unwrap();
    assert_eq!(u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize, bytes.len() - 4);
    assert!(String::from_utf8_lossy(&bytes).contains("unrelated shell"));
    ms.reboot();
    let restored = ms.ok(&["restore"]);
    assert_eq!(restored.lines().count(), 33, "whole file of {} bytes", bytes.len());
}
