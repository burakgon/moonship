//! The card of the computers: what each saved one says and does, adding one,
//! changing its address, removing it, and the code a phone scans. A stand-in
//! for ssh answers as the host it is asked for; nothing of the user's own SSH
//! is used.
use super::*;

/// Writes the stand-in: `studio` and `studio.local` reach the other
/// Moonship, `slow-…` never answers, `refused-…` refuses the key and
/// `late-…` does so once `refuses` is there, anything else does not answer at
/// once. Each host asked for is noted in `dialed`.
pub(super) fn stand_in(here: &Client, there: &Client) {
    use std::os::unix::fs::PermissionsExt;
    let script = format!(
        r#"#!/bin/sh
host=""; seen=""
for a in "$@"; do
  if [ -n "$seen" ] && [ -z "$host" ]; then host="$a"; fi
  [ "$a" = "--" ] && seen=1
done
echo "$host" >> '{here}/dialed'
case "$host" in
  studio|studio.local) echo $$ >> '{here}/connections'; exec /usr/bin/env -i {sealed} SHELL='{there}.lab/shell/sh' PATH=/usr/bin:/bin MOONSHIP_RUNTIME_DIR='{there}/r' MOONSHIP_RESTORE='{there}/state/restore' MOONSHIP_SETTINGS='{there}/config/settings' MOONSHIP_AWAKE_TOOL= MOONSHIP_TEST_SYSTEM_BIN='{there}.lab/system-bin' '{bin}' bridge serve ;;
  slow-*) exec sleep 20 ;;
  refused-*) echo 'Permission denied (publickey).' >&2; exit 255 ;;
  late-*) while [ -d '{here}' ] && [ ! -e '{here}/refuses' ]; do sleep 0.05; done; echo 'Permission denied (publickey).' >&2; exit 255 ;;
  *) echo "ssh: connect to host $host port 22: Operation timed out" >&2; exit 255 ;;
esac
"#,
        here = here.0.display(),
        there = there.0.display(),
        sealed = crate::sealed::words(&there.lab(), &there.0),
        bin = env!("CARGO_BIN_EXE_moonship"),
    );
    let ssh = here.0.join("ssh");
    std::fs::write(&ssh, script).unwrap();
    crate::stand_ins::ready_to_run(&ssh);
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// The hosts the stand-in was asked for.
fn dialed(here: &Client) -> String {
    std::fs::read_to_string(here.0.join("dialed")).unwrap_or_default()
}

/// The line of the scene that starts with these words.
pub(super) fn line(app: &mut App, start: &str) -> String {
    let scene = app.scene();
    scene.lines().find(|line| line.starts_with(&format!("{start} "))).map(str::to_owned).unwrap_or_else(|| panic!("no {start}: {scene}"))
}

/// Where the thing named by these words is, in pixels.
fn place(scene: &str, start: &str) -> [i32; 4] {
    let line = scene.lines().find_map(|line| line.strip_prefix(&format!("{start} "))).unwrap_or_else(|| panic!("no {start}: {scene}"));
    let n: Vec<i32> = line.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    [n[0], n[1], n[2], n[3]]
}

/// Waits until the line that starts with `start` has these words.
#[track_caller]
pub(super) fn says(app: &mut App, start: &str, words: &str) {
    let deadline = patience();
    loop {
        let scene = app.scene();
        if scene.lines().any(|line| line.starts_with(&format!("{start} ")) && line.contains(words)) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "{start} never said {words:?}: {scene}");
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
}

pub(super) fn saved(here: &Client) -> String {
    here.ok(&["bridge", "list"])
}

#[test]
fn the_card_shows_every_computer_dials_none_and_a_disconnect_leaves_its_terminals_running() {
    let pair = Pair::new();
    stand_in(&pair.here, &pair.there);
    let id = pair.there.ok(&["open", "--", "cat"]);
    pair.here.ok(&["bridge", "add", "build", "b@2001:db8::2", "--port", "2222", "--identity", "/keys/build"]);
    pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| !app.way("studio").is_empty());
    // The computer button's menu has the card as its last row.
    app.click("button computers");
    app.choose("Computers and Phones…");
    says(&mut app, "computers-row studio", "online | studio | Online · dev@studio");
    // Its account, address and port, never the rest of its route.
    assert!(line(&mut app, "computers-row build").contains("offline | build | Not connected · b@[2001:db8::2]:2222"));
    assert!(!app.scene().contains("/keys/build"));
    assert_eq!(line(&mut app, "computers-button build").split(' ').next_back(), Some("Connect"));
    // Looking dials nothing.
    assert_eq!(dialed(&pair.here), "");
    app.click("computers-button studio");
    until(|| pair.here.ok(&["bridge", "status", "studio"]).contains("offline"));
    says(&mut app, "computers-row studio", "offline | studio | Not connected");
    assert!(pair.there.ok(&["layout"]).contains(&format!("tab {}", id.trim())));
    // A press on its row connects it again and shows it.
    app.click("computers-row studio");
    until(|| app.scene().contains("active-computer studio "));
    assert!(!app.scene().contains("computers card "));
    assert_eq!(dialed(&pair.here).lines().collect::<Vec<_>>(), ["studio"]);
}

#[test]
fn a_computer_added_by_keyboard_alone_connects_and_is_shown() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    let id = here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    says(&mut app, "computers-says", "Work on another computer as if it were this one.");
    // Return does the main thing: a new computer.
    send_key(&mut app, 0x24, 0);
    says(&mut app, "computers card", " add");
    assert!(line(&mut app, "computers-field address").contains(" focus "));
    app.ask("commit dev@stuxdio");
    for _ in 0..3 {
        send_key(&mut app, 0x7b, 0);
    }
    send_key(&mut app, 0x33, 0);
    says(&mut app, "computers-field address", "text dev@studio");
    // The name follows the address.
    says(&mut app, "computers-field name", "follows text studio");
    // What is pasted is one line, without the spaces around it.
    app.ask("command 21");
    app.ask("paste    dev@studio.local");
    says(&mut app, "computers-field address", "dev@studio.local");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer studio "));
    assert!(!app.scene().contains("computers card "));
    assert!(saved(&here).contains("studio\tdev@studio.local\tonline"), "{}", saved(&here));
    assert!(here.ok(&["read", id.trim()]).trim().is_empty(), "keys reached the Terminal behind");
}

/// A computer just added is shown without the page new work was written on
/// for the one before, whose words wait there for their project.
#[test]
fn a_computer_just_added_is_shown_without_the_new_work_written_for_the_one_before() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    terminal_in(&here, "Orbit", "Shell");
    terminal_in(&there, "Harbor", "Shell");
    let mut app = App::start(&here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Fix the paste");
    app.menu_from("button computers");
    app.choose("Add a Computer…");
    says(&mut app, "computers card", " add");
    app.ask("commit dev@studio");
    send_key(&mut app, 0x24, 0);
    see(&mut app, "active-computer studio ");
    assert!(!app.scene().contains("new-workspace page "), "{}", app.scene());
    until(|| app.row("studio.Harbor").is_some_and(|row| row.front));
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    says(&mut app, "new-words field", " text ");
    assert!(!app.scene().contains("Fix the paste"), "{}", app.scene());
    app.back_to("local.Orbit");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    says(&mut app, "new-words field", " text Fix the paste");
    assert!(!here.ok(&["projects", "list"]).contains("Fix the paste"));
}

/// Its form, opened from the computer button's menu, stands on the page of
/// the computers and has what is typed, whatever was in front: a page makes
/// room for both, and a file is there again as it was once they are left.
#[test]
fn the_form_from_the_menu_takes_the_address_over_a_page_and_over_a_file() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    std::fs::write(host.0.join("Orbit/notes.txt"), "Original").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    for (at, page) in ["new-workspace page ", "\ntasks ", "\npulls ", "\nfiles-lines "].into_iter().enumerate() {
        match page {
            "\ntasks " => drop(app.ask("command 400")),
            "\npulls " => drop(app.ask("command 121")),
            "\nfiles-lines " => {
                app.show_files("file notes.txt");
                app.click("explorer-file notes.txt");
            }
            _ => drop(app.ask("command 81")),
        }
        see(&mut app, page);
        app.menu_from("button computers");
        app.choose("Add a Computer…");
        says(&mut app, "computers card", " add");
        app.ask("select-all");
        app.ask(&format!("commit dev@there{at}"));
        says(&mut app, "computers-field address", &format!(" text dev@there{at}"));
        assert!(!app.scene().contains(page), "{page:?} is under the form: {}", app.scene());
        send_key(&mut app, 0x35, 0);
        says(&mut app, "computers card", " list");
        send_key(&mut app, 0x35, 0);
        until(|| !app.scene().contains("\ncomputers card "));
    }
    // The file alone is of the Terminal: nothing of the address is in it.
    see(&mut app, "\nfiles-lines ");
    app.ask("select-all");
    let words = app.ask("copy");
    assert!(words.contains("Original") && !words.contains("there"), "{words}");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    assert!(app.scene().lines().any(|line| line.starts_with("new-words field ") && line.ends_with(" text ")), "{}", app.scene());
}

#[test]
fn one_that_fails_keeps_what_was_typed_says_why_and_is_left_out_until_it_connects() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    app.click("computers-add");
    app.ask("commit ops@refused-box");
    says(&mut app, "computers-field name", "follows text refused-box");
    app.click("computers-main");
    says(&mut app, "computers-hint", "wrong");
    assert!(line(&mut app, "computers-hint").ends_with(" The key was refused. Check ~/.ssh/config, then try again."));
    assert!(line(&mut app, "computers-main").ends_with(" Try Again"));
    assert!(line(&mut app, "computers-field address").ends_with("text ops@refused-box"));
    // Never online, it is not kept.
    assert!(!saved(&here).contains("refused-box"), "{}", saved(&here));
    // Another address: what went wrong is said no more, and it connects.
    app.ask("command 21");
    app.ask("paste dev@studio");
    says(&mut app, "computers-hint", "plain");
    assert!(line(&mut app, "computers-main").ends_with(" Connect"));
    says(&mut app, "computers-field name", "follows text studio");
    app.click("computers-main");
    until(|| app.scene().contains("active-computer studio "));
    let list = saved(&here);
    assert!(list.contains("studio\tdev@studio\t") && !list.contains("refused"), "{list}");
}

/// A computer that was being added as its form was put away leaves the list
/// again where it could not connect: the window says so and why, over
/// Settings and without it, and the form has what was typed.
#[test]
fn one_that_fails_once_its_form_was_put_away_is_told_and_keeps_what_was_typed() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    let told = |app: &mut App| app.scene().lines().any(|line| line.starts_with("toast ") && line.contains(" late-box was not added. The key was refused. "));
    // By the clock it could do so before its form was put away.
    let refuses = here.0.join("refuses");
    app.ask("computers");
    app.click("computers-add");
    app.ask("commit ops@late-box");
    app.click("computers-main");
    says(&mut app, "computers-main", "off Connecting…");
    // ⌘W: Settings' list again, where it connects.
    app.ask("command 7");
    says(&mut app, "computers-row late-box", "connecting | late-box");
    std::fs::write(&refuses, "").unwrap();
    until(|| told(&mut app));
    // All of it, on a further line: it was cut before why.
    let [.., high] = rect_of(&app.scene(), "toast 0 ");
    assert!(high > 72, "{}", app.scene());
    until(|| !app.scene().contains("\ncomputers-row late-box "));
    let kept = |app: &mut App| {
        app.click("computers-add");
        says(app, "computers-field address", "text ops@late-box");
        assert!(line(app, "computers-hint").ends_with(" The key was refused. Check ~/.ssh/config, then try again."));
    };
    kept(&mut app);
    until(|| !told(&mut app));
    // Tried again, with Settings closed over it.
    std::fs::remove_file(&refuses).unwrap();
    app.click("computers-main");
    app.ask("command 7");
    app.ask("command 1");
    until(|| !app.scene().contains("\nsetting card "));
    std::fs::write(&refuses, "").unwrap();
    until(|| told(&mut app));
    app.ask("computers");
    kept(&mut app);
}

#[test]
fn cancel_stops_a_computer_connecting_and_that_is_no_failure() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    here.ok(&["bridge", "add", "slow", "dev@slow-box"]);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    app.click("computers-button slow");
    says(&mut app, "computers-row slow", "connecting | slow | Connecting…");
    says(&mut app, "computers-button slow", "Cancel");
    app.click("computers-button slow");
    says(&mut app, "computers-row slow", "offline | slow | Not connected · dev@slow-box");
    // A new one stopped while it connects is left out.
    app.click("computers-add");
    app.ask("commit dev@slow-two");
    app.click("computers-main");
    says(&mut app, "computers-main", "off Connecting…");
    app.click("computers-cancel");
    says(&mut app, "computers card", " list");
    until(|| !saved(&here).contains("slow-two"));
    assert!(!line(&mut app, "computers-row slow").contains("failed"));
}

#[test]
fn what_is_asked_of_a_computer_while_it_connects_is_done_once_that_stops() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    here.ok(&["bridge", "add", "slow", "dev@slow-box"]);
    here.ok(&["bridge", "add", "later", "dev@slow-later"]);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    // Its menu disconnects it while it connects.
    app.click("computers-button later");
    says(&mut app, "computers-row later", "connecting |");
    app.click("computers-more later");
    app.choose("Disconnect");
    says(&mut app, "computers-row later", "offline | later | Not connected");
    // Removed while it connects: it stops, then goes.
    app.click("computers-button slow");
    says(&mut app, "computers-row slow", "connecting |");
    app.click("computers-more slow");
    app.choose("Remove…");
    app.click("remove-computer remove");
    until(|| !saved(&here).contains("slow\t"));
    app.ask("mouse move 0 1 1");
    until(|| !app.scene().contains("computers-row slow "));
}

#[test]
fn changing_an_address_keeps_the_name_and_removing_asks_and_leaves_its_terminals_running() {
    let pair = Pair::new();
    stand_in(&pair.here, &pair.there);
    let id = pair.there.ok(&["open", "--", "cat"]);
    pair.here.ok(&["bridge", "add", "build", "b@2001:db8::2"]);
    pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| !app.way("build").is_empty());
    app.ask("computers");
    see(&mut app, "\ncomputers-row build ");
    app.click("computers-more build");
    // Itself, how it stands, its settings, and last what takes it away: no
    // red, as nothing there is deleted.
    let offered = app.menu();
    assert_eq!(offered, ["Show", "Connect", "Edit…", "Remove…"]);
    assert!(!app.scene().contains(" danger "), "{}", app.scene());
    // A right press on its row offers the same, where the pointer is.
    let (x, y) = app.center_of("computers-row build");
    assert_eq!(app.menu_of("computers-row build"), offered);
    let shown = app.scene();
    assert!(shown.contains(&format!("\nmenu shown {x} {y} ")), "{x} {y}: {shown}");
    app.choose("Edit…");
    says(&mut app, "computers card", " edit");
    says(&mut app, "computers-field name", "fixed text build");
    app.ask("command 21");
    app.ask("paste b@2001:db8::9 --port 2222");
    app.click("computers-main");
    says(&mut app, "computers card", " list");
    assert!(saved(&pair.here).contains("build\tb@2001:db8::9 --port 2222\t"), "{}", saved(&pair.here));
    // Removing asks first; Cancel keeps it.
    app.click("computers-more studio");
    app.choose("Remove…");
    see(&mut app, "remove-computer card ");
    let scene = app.scene();
    assert!(scene.contains("Remove “studio”?") && scene.contains("Its terminals keep running there.") && scene.contains("It disconnects first."), "{scene}");
    app.click("remove-computer cancel");
    assert!(pair.here.ok(&["bridge", "status", "studio"]).contains("online"));
    app.click("computers-more studio");
    app.choose("Remove…");
    app.click("remove-computer remove");
    until(|| !saved(&pair.here).contains("studio\t"));
    assert!(pair.there.ok(&["layout"]).contains(&format!("tab {}", id.trim())));
}

#[test]
fn a_held_button_whose_computer_changed_meanwhile_does_nothing() {
    let pair = Pair::new();
    stand_in(&pair.here, &pair.there);
    pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    says(&mut app, "computers-button studio", "Disconnect");
    let [x, y, w, h] = place(&app.scene(), "computers-button studio");
    app.ask(&format!("mouse down 0 {} {}", x + w / 2, y + h / 2));
    // Disconnected elsewhere while the button is held: now it would connect.
    pair.run(&["bridge", "disconnect", "studio"]);
    says(&mut app, "computers-button studio", "Connect");
    app.ask(&format!("mouse up 0 {} {}", x + w / 2, y + h / 2));
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(pair.here.ok(&["bridge", "status", "studio"]).contains("offline"));
    assert_eq!(dialed(&pair.here), "");
}

#[test]
fn keys_on_the_card_reach_no_terminal_and_escape_unwinds_without_saving() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    let id = here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    see(&mut app, "computers card ");
    // Letters, a space and Backspace do nothing on the rows.
    for key in ["0e 0 65 65 65", "00 0 61 61 61", "18 20000 2b 3d 2b", "31 0 20 20 20", "33 0 - - -"] {
        app.ask(&format!("key down {key}"));
    }
    app.ask("commit typed");
    says(&mut app, "computers card", " list");
    // What is wrong is said before anything is saved.
    send_key(&mut app, 0x24, 0);
    app.ask("commit ssh dev@demo.local");
    send_key(&mut app, 0x24, 0);
    says(&mut app, "computers-hint", "wrong");
    assert!(line(&mut app, "computers-hint").ends_with(" Leave out “ssh”: dev@demo.local is enough."));
    app.ask("command 21");
    app.ask("paste dev@demo.local:2222");
    send_key(&mut app, 0x24, 0);
    assert!(line(&mut app, "computers-hint").ends_with(" Write the port apart: demo.local --port 2222."));
    // A click at the field's start puts the caret there.
    let [x, y, _, h] = place(&app.scene(), "computers-field address");
    app.ask(&format!("click {} {}", x + 2, y + h / 2));
    app.ask("commit x");
    says(&mut app, "computers-field address", "text xdev@demo.local:2222");
    send_key(&mut app, 0x35, 0);
    says(&mut app, "computers card", " list");
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("computers card "));
    assert!(!saved(&here).contains("demo"));
    assert_eq!(dialed(&here), "");
    assert!(here.ok(&["read", id.trim()]).trim().is_empty(), "keys reached the Terminal behind");
    // What was written is there again.
    app.ask("computers");
    send_key(&mut app, 0x24, 0);
    says(&mut app, "computers-field address", "text xdev@demo.local:2222");
}

/// The list's rows as they stand: where each is and what it says.
fn rows_of(scene: &str) -> Vec<String> {
    scene.lines().filter(|line| line.starts_with("computers-row ")).map(str::to_owned).collect()
}

/// The form is gone, and Settings stands as it stood: Computers and
/// Phones, scrolled as far, its rows where they were.
#[track_caller]
fn given_back(app: &mut App, rows: &[String]) {
    says(app, "computers card", " list");
    let scene = app.scene();
    assert!(scene.contains("\nsetting card ") && scene.contains("\nsetting-page computers-and-phones "), "{scene}");
    assert_eq!(rows_of(&scene), rows, "{scene}");
}

#[test]
fn the_form_opened_from_settings_stands_over_it_and_esc_command_w_and_cancel_give_it_back_as_it_was() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    for n in 1..=12 {
        here.ok(&["bridge", "add", &format!("box-{n:02}"), &format!("dev@refused-{n:02}")]);
    }
    let id = here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    says(&mut app, "computers-row box-01", "box-01");
    // The page scrolled down a little.
    let before = rows_of(&app.scene());
    super::network_page::reach(&mut app, "computers-more box-09");
    let rows = rows_of(&app.scene());
    assert_ne!(rows, before);
    // Add a Computer…, in the page's head: the form over Settings, which
    // stays under it. Esc gives Settings back.
    app.click("computers-add");
    says(&mut app, "computers card", " add");
    assert!(app.scene().contains("\nsetting card "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    given_back(&mut app, &rows);
    // A row's Edit…: ⌘W, the same.
    app.click("computers-more box-09");
    app.choose("Edit…");
    says(&mut app, "computers card", " edit");
    assert!(app.scene().contains("\nsetting card "), "{}", app.scene());
    app.ask("command 7");
    given_back(&mut app, &rows);
    // Cancel, the same.
    app.click("computers-add");
    says(&mut app, "computers card", " add");
    app.click("computers-cancel");
    given_back(&mut app, &rows);
    // A press outside the form closes it alone: the list of sections under
    // it keeps Computers and Phones.
    app.click("computers-add");
    says(&mut app, "computers card", " add");
    let general = place(&app.scene(), "setting section-general");
    let (x, y) = (general[0] + 8, general[1] + general[3] / 2);
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {x} {y}"));
    given_back(&mut app, &rows);
    // Esc again closes Settings. Nothing reached the Terminal, nothing was
    // dialed.
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nsetting card "));
    assert!(!app.scene().contains("computers card "), "{}", app.scene());
    assert!(here.ok(&["read", id.trim()]).trim().is_empty(), "keys reached the Terminal behind");
    assert_eq!(dialed(&here), "");
}

/// The computers that stay are in sight as the others leave a list that was
/// scrolled to its end.
#[test]
fn the_computers_left_stay_in_sight_as_the_list_gets_short() {
    let here = Client::new();
    let name = |n: usize| format!("box-{n:02}");
    for n in 1..=20 {
        here.ok(&["bridge", "add", &name(n), &format!("dev@refused-{n:02}")]);
    }
    let mut app = App::start(&here, &["app", "--control"]);
    app.ask("computers");
    says(&mut app, "computers-row box-01", "box-01");
    let card = place(&app.scene(), "computers card");
    app.ask(&format!("wheel {} {} -400", card[0] + card[2] / 2, card[1] + card[3] * 2 / 3));
    until(|| app.scene().contains("\ncomputers-row box-20 "));
    for n in 1..20 {
        here.ok(&["bridge", "remove", &name(n)]);
    }
    until(|| rows_of(&app.scene()).len() == 1 && app.scene().contains("\ncomputers-row box-20 "));
}

#[test]
fn connect_and_save_in_the_form_over_settings_do_what_they_did() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    here.ok(&["bridge", "add", "build", "b@2001:db8::2"]);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    // Save: a row's Edit…, another address; Settings is there again.
    app.click("computers-more build");
    app.choose("Edit…");
    says(&mut app, "computers card", " edit");
    app.ask("command 21");
    app.ask("paste b@2001:db8::9 --port 2222");
    app.click("computers-main");
    says(&mut app, "computers card", " list");
    assert!(app.scene().contains("\nsetting-page computers-and-phones "), "{}", app.scene());
    assert!(saved(&here).contains("build\tb@2001:db8::9 --port 2222\t"), "{}", saved(&here));
    // Connect: a new one connects and is shown, and Settings goes with
    // the form.
    app.click("computers-add");
    says(&mut app, "computers card", " add");
    app.ask("commit dev@studio.local");
    app.click("computers-main");
    until(|| app.scene().contains("active-computer studio "));
    let scene = app.scene();
    assert!(!scene.contains("computers card ") && !scene.contains("\nsetting card "), "{scene}");
    assert!(saved(&here).contains("studio\tdev@studio.local\tonline"), "{}", saved(&here));
}

#[test]
fn the_buttons_and_the_field_in_use_stay_in_sight_of_a_small_window() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    here.ok(&["bridge", "add", "one", "dev@refused-one"]);
    here.ok(&["bridge", "add", "a-computer-with-a-rather-long-name", "someone@a-very-long-host-name.example.com", "--port", "2222"]);
    here.ok(&["open", "--", "cat"]);
    std::fs::create_dir_all(here.0.join("config")).unwrap();
    std::fs::write(here.0.join("config/settings"), "theme = light\n").unwrap();
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("resize 320 240");
    app.ask("computers");
    see(&mut app, "computers-phone ");
    see(&mut app, "map-bar ");
    // The rows are under the map.
    let row = "computers-button a-computer-with-a-rather-long-name";
    let scene = app.scene();
    let card = place(&scene, "computers card");
    let inside = |r: [i32; 4]| r[2] > 0 && r[3] > 0 && r[0] >= card[0] && r[1] >= card[1] && r[0] + r[2] <= card[0] + card[2] && r[1] + r[3] <= card[1] + card[3];
    let middle = format!("{} {}", card[0] + card[2] / 2, card[1] + card[3] / 2);
    until(|| {
        let scene = app.scene();
        let there = scene.contains(&format!("\n{row} ")) && inside(place(&scene, row));
        if !there {
            app.ask(&format!("wheel {middle} -2"));
        }
        there
    });
    let scene = app.scene();
    let apart = |a: [i32; 4], b: [i32; 4]| a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
    // The page's head keeps Connect a Phone…; Add a Computer…, with no
    // room of its own, is in its "…".
    let (more, phone) = (place(&scene, "computers-page-more"), place(&scene, "computers-phone"));
    assert!(inside(more) && inside(phone) && apart(more, phone) && !scene.contains("\ncomputers-add "), "{scene}");
    assert!(apart(place(&scene, row), place(&scene, "computers-more a-computer-with-a-rather-long-name")), "{scene}");
    assert_eq!(app.menu_from("computers-page-more"), ["Add a Computer…"]);
    app.choose("Add a Computer…");
    app.ask("commit dev@nowhere.example");
    app.click("computers-main");
    says(&mut app, "computers-hint", "wrong");
    let scene = app.scene();
    let card = place(&scene, "computers card");
    assert!(card[1] >= 0, "{scene}");
    let inside = |r: [i32; 4]| r[2] > 0 && r[3] > 0 && r[0] >= card[0] && r[1] >= card[1] && r[0] + r[2] <= card[0] + card[2] && r[1] + r[3] <= card[1] + card[3];
    let [address, name, back, main] = ["computers-field address", "computers-field name", "computers-cancel", "computers-main"].map(|what| place(&scene, what));
    let hint = place(&scene, "computers-hint wrong");
    for r in [address, name, back, main, hint] {
        assert!(inside(r), "{r:?} {scene}");
    }
    assert!(address[1] + address[3] <= name[1] && name[1] + name[3] <= hint[1] && hint[1] + hint[3] <= main[1], "{scene}");
    // All of what went wrong, not cut short.
    let said = line(&mut app, "computers-hint");
    assert!(said.ends_with(" nowhere.example did not answer. Is it on, and can you reach it with ssh?") && !said.contains(" cut "), "{said}");
}

#[test]
fn another_computers_moonship_working_here_can_be_disconnected_and_nothing_else() {
    let pair = Pair::new();
    pair.there.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.there, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    see(&mut app, "computers-row @");
    let scene = app.scene();
    let row = scene.lines().find(|line| line.starts_with("computers-row @")).unwrap();
    assert!(row.contains(" incoming |") && row.contains("Working on this "), "{scene}");
    let name = row.split(' ').nth(1).unwrap();
    assert!(line(&mut app, &format!("computers-button {name}")).ends_with(" Disconnect"));
    assert!(!scene.contains(&format!("computers-more {name}")), "{scene}");
}

/// What the app of a phone says here over SSH on every new connection, with
/// what it wants, and what it is told.
pub(super) fn phone(here: &Client, id: &str, wants: &str) -> String {
    use std::{io::Write as _, process::Stdio};
    let told = format!(r#"{{"network":1,"phone":{{"id":"{id}","name":"iPhone 17 Pro","model":"iPhone 17 Pro","kind":"phone","system":"iOS 27.3","app":"0.43.0"}},"do":[{wants}]}}"#);
    let mut child = here.command(&["network", "phone"]).env("SSH_CONNECTION", "192.0.2.9 50000 192.0.2.1 22").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(&[&(told.len() as u32).to_be_bytes()[..], told.as_bytes()].concat()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout[4..]).into_owned()
}

#[test]
fn a_phone_gets_every_computer_by_one_press_under_the_map_and_is_removed_by_its_row() {
    let (here, there) = (Client::new(), Client::new());
    stand_in(&here, &there);
    here.ok(&["bridge", "add", "studio", "dev@studio"]);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("\npane "));
    app.ask("computers");
    says(&mut app, "computers-phones-says", "No phone is connected yet");
    let (one, spare) = ("8f1c02d47ab95e3360cc1f2a9b7e54d1", "0c4f6d2e8a1b4c5d9e7f3a2b1c0d9e8f");
    assert!(phone(&here, one, "").contains(r#""yours":false"#));
    phone(&here, spare, r#"{"name":"Spare"}"#);
    says(&mut app, &format!("computers-held phone:{one}"), " | iPhone 17 Pro | Last seen today · iOS 27.3");
    says(&mut app, &format!("computers-held phone:{spare}"), " | Spare | Last seen today · iOS 27.3");
    // By its name alone: nothing of what only Moonship knows it by.
    let scene = app.scene();
    let read: Vec<&str> = scene.lines().filter(|line| line.starts_with("computers-held") || line.starts_with("map-")).filter_map(|line| Some(line.split_once(" | ")?.1)).collect();
    assert!(!["SSH", "key", "Revoke", one, spare].iter().any(|word| read.concat().contains(word)), "{scene}");
    // Nobody has said yet what the two are to have: they are offered all of
    // them, and with the press they have them there too.
    says(&mut app, "map-bar", " do not have both computers.");
    says(&mut app, "map-button 0", " | Connect All");
    app.click("map-button 0");
    until(|| [one, spare].iter().all(|id| phone(&here, id, "").contains(r#""all":true"#) && phone(&here, id, "").contains(r#""yours":true"#)));
    // Nothing is offered any more, and what is left to say is the computer's.
    says(&mut app, "map-bar", " quiet | studio is disconnected.");
    // A tick that is taken back is taken back there.
    app.click(&format!("map-device phone:{spare}"));
    says(&mut app, "map-bar", " | Spare has both computers.");
    app.click("map-badge computer:studio");
    until(|| phone(&here, spare, "").contains(r#""yours":false"#));
    assert!(phone(&here, one, "").contains(r#""yours":true"#));
    // What goes with a phone is said before it goes, and Cancel keeps it.
    let remove = format!("computers-held-remove phone:{one}");
    super::network_page::reach(&mut app, &remove);
    app.click(&remove);
    see(&mut app, "\nremove-phone card ");
    let scene = app.scene();
    assert!(scene.contains(", nor reach studio through it.\n"), "{scene}");
    // Last, what removing it does not do: whoever lost it has more to do.
    let last = scene.lines().rfind(|line| line.starts_with("remove-phone-says "));
    assert_eq!(last, Some("remove-phone-says Busy It can still sign in over SSH with your account\u{2019}s password or key. If you lost it, change them too."));
    app.click("remove-phone cancel");
    assert!(phone(&here, one, "").contains(r#""you":"#));
    app.click(&remove);
    see(&mut app, "\nremove-phone card ");
    app.click("remove-phone remove");
    until(|| !app.scene().contains(" iPhone 17 Pro |"));
    says(&mut app, &format!("computers-held phone:{spare}"), " | Spare | ");
    let told = phone(&here, one, "");
    assert!(!told.contains(r#""you":"#) && !told.contains("studio"), "{told}");
    assert!(phone(&here, spare, "").contains(r#""you":"#));

    // One that only ever came over Direct has no other way in to hear of.
    crate::network::let_in(&here, true);
    let mut remove = String::new();
    until(|| {
        let scene = app.scene();
        let row = scene.lines().filter_map(|line| line.strip_prefix("computers-held ")).find(|row| row.contains(" | Phone | Connected today"));
        remove = row.map_or_else(String::new, |row| format!("computers-held-remove {}", row.split(' ').next().unwrap()));
        !remove.is_empty()
    });
    super::network_page::reach(&mut app, &remove);
    app.click(&remove);
    see(&mut app, "\nremove-phone card ");
    let scene = app.scene();
    assert!(scene.contains(" Remove this phone?\n") && !scene.contains("SSH"), "{scene}");
}

#[cfg(debug_assertions)]
#[test]
fn a_phone_gets_the_code_of_the_network_chosen_and_nothing_is_dialed() {
    for sample in ["example", "missing"] {
        let (here, there) = (Client::new(), Client::new());
        stand_in(&here, &there);
        here.ok(&["open", "--", "cat"]);
        let path = format!("{}:/usr/bin:/bin", here.0.display());
        let mut app = App::launch(here.command(&["app", "--control"]).env("PATH", path).env("MOONSHIP_TEST_PHONE_CARD", sample));
        until(|| app.scene().contains("\npane "));
        app.ask("computers");
        app.click("computers-phone");
        if sample == "missing" {
            says(&mut app, "computers card", " phone-help");
            assert!(!app.scene().contains("computers-code "));
            assert!(line(&mut app, "computers-says").to_lowercase().contains("then try again"));
            send_key(&mut app, 0x35, 0);
            says(&mut app, "computers card", " list");
            continue;
        }
        see(&mut app, "computers-code ");
        let scene = app.scene();
        // The scene names the network, never an address or a key.
        assert!(!scene.contains("192.0.2.") && !scene.contains("SHA256:"), "{scene}");
        assert!(line(&mut app, "computers-network").ends_with(" Local network"));
        let copied = |app: &mut App| {
            app.ask("copy");
            app.ask("pasteboard")
        };
        let local = copied(&mut app);
        assert!(local.contains("192.0.2.15") && local.contains("SHA256:") && !local.contains("198.51."), "{local}");
        assert_eq!(app.menu_from("computers-network"), ["Local network", "Tailscale", "Local network and Tailscale"]);
        app.choose("Tailscale");
        let tail = copied(&mut app);
        assert!(tail.contains("198.51.100.5") && !tail.contains("192.0.2."), "{tail}");
        app.click("computers-network");
        app.choose("Local network and Tailscale");
        let both = copied(&mut app);
        assert!(both.contains("192.0.2.15") && both.contains(r#""alternate":"198.51.100.5""#), "{both}");
        send_key(&mut app, 0x35, 0);
        says(&mut app, "computers card", " list");
        assert_eq!(dialed(&here), "");
    }
}
