//! The conversations used last, gone through with a key held, over every
//! computer and from every window.
use super::keys::key;
use super::onward::talk;
use super::own_window::{comes_forward, keys_to, main_window, numbers, open, project, within};
use super::*;

const RECENT: &str = "command 312";
const SHIFT: usize = 1 << 17;
const CONTROL: usize = 1 << 18;

/// Holds Control down, or lets go of it.
fn hold(app: &mut App, down: bool) {
    app.ask(if down { "key flags 3b 40001 - - -" } else { "key flags 3b 0 - - -" });
}

/// Presses the keys the person gave it, Control and the key under Esc.
fn press(app: &mut App, back: bool) {
    key(app, 0x32, CONTROL | if back { SHIFT } else { 0 }, "`");
}

/// The rows of the card, the chosen one with a star.
fn card(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let rows = scene.lines().filter_map(|line| line.strip_prefix("recent ")?.splitn(6, ' ').nth(5));
    rows.map(|row| row.strip_prefix("chosen ").map_or_else(|| row.to_owned(), |row| format!("* {row}"))).collect()
}

/// A window with three conversations, of which the second was gone to last,
/// then the first, then the third.
fn three(host: &Client) -> (App, [String; 3]) {
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "keybind = ctrl+backquote=recent_conversations\n").unwrap();
    let all = [talk(host, "Atlas", "First look"), talk(host, "Orbit", "Second look"), talk(host, "Orbit", "Third look")];
    let mut app = main_window(host, &all[2]);
    for id in [&all[0], &all[1]] {
        until(|| agent_row(&mut app, &format!("local.{id}")).is_some());
        app.click(&format!("agent local.{id}"));
        see(&mut app, &format!("\npane {id} "));
    }
    (app, all)
}

#[test]
fn held_keys_go_through_the_conversations_used_last_and_letting_go_leads_there() {
    let host = Client::new();
    let (mut app, [first, second, third]) = three(&host);
    // Pressed and let go of, they lead to the one before, and back again.
    for id in [&first, &second] {
        hold(&mut app, true);
        press(&mut app, false);
        hold(&mut app, false);
        see(&mut app, &format!("\npane {id} "));
        assert_eq!(card(&mut app), [""; 0]);
    }
    // Held, each press goes one on, and the card shows where.
    hold(&mut app, true);
    press(&mut app, false);
    press(&mut app, false);
    assert_eq!(card(&mut app), ["Second look | Orbit", "First look | Atlas", "* Third look | Orbit"]);
    maybe_save_frame(&mut app, &host.0, "recents");
    press(&mut app, false);
    assert_eq!(card(&mut app)[0], "* Second look | Orbit");
    // With Shift they go back, and so do the keys of the tabs.
    press(&mut app, true);
    assert_eq!(card(&mut app)[2], "* Third look | Orbit");
    key(&mut app, 0x30, CONTROL | SHIFT, "\t");
    assert_eq!(card(&mut app)[1], "* First look | Atlas");
    key(&mut app, 0x30, CONTROL, "\t");
    hold(&mut app, false);
    see(&mut app, &format!("\npane {third} "));
    assert_eq!(card(&mut app), [""; 0]);
    // Escape leaves all as it is, whatever else is pressed before.
    hold(&mut app, true);
    press(&mut app, false);
    press(&mut app, false);
    key(&mut app, 0, CONTROL, "a");
    key(&mut app, 0x35, CONTROL, "\u{1b}");
    assert_eq!(card(&mut app), [""; 0]);
    hold(&mut app, false);
    app.still();
    assert!(app.scene().contains(&format!("\npane {third} ")), "{}", app.scene());
}

#[test]
fn from_the_menu_the_card_stays_until_one_is_pressed_and_what_was_put_away_is_not_in_it() {
    let host = Client::new();
    let (mut app, [first, second, third]) = three(&host);
    app.ask(RECENT);
    see(&mut app, "\nrecents card ");
    assert!(app.scene().lines().any(|line| line.starts_with("recents card ") && line.ends_with(" stays")), "{}", app.scene());
    assert_eq!(card(&mut app), ["Second look | Orbit", "* First look | Atlas", "Third look | Orbit"]);
    // A key let go of is none that was held for it.
    hold(&mut app, true);
    hold(&mut app, false);
    assert_eq!(card(&mut app).len(), 3);
    // A press beside it puts it away, and does no more than that.
    app.ask("mouse down 0 640 700");
    app.ask("mouse up 0 640 700");
    assert_eq!(card(&mut app), [""; 0]);
    assert!(app.scene().contains(&format!("\npane {second} ")), "{}", app.scene());
    app.menu_of(&format!("agent local.{first}"));
    app.choose("Mark as Done");
    until(|| agent_row(&mut app, &format!("local.{first}")).is_none());
    app.ask(RECENT);
    see(&mut app, "\nrecents card ");
    assert_eq!(card(&mut app), ["Second look | Orbit", "* Third look | Orbit"]);
    app.click("recent 1");
    see(&mut app, &format!("\npane {third} "));
    assert_eq!(card(&mut app), [""; 0]);
    // With none to go to it says so.
    app.menu_of(&format!("agent local.{second}"));
    app.choose("Mark as Done");
    until(|| agent_row(&mut app, &format!("local.{second}")).is_none());
    app.ask(RECENT);
    until(|| app.scene().contains(" There is no other conversation to go to."));
    assert_eq!(card(&mut app), [""; 0]);
}

#[test]
fn a_conversation_of_another_computer_is_as_near_as_one_of_this() {
    let pair = Pair::new();
    let (here, there) = (talk(&pair.here, "Orbit", "Second look"), talk(&pair.there, "Comet", "First look"));
    let mut app = main_window(&pair.here, &here);
    let (one, other) = (format!("local.{here}"), format!("studio.{there}"));
    until(|| agent_row(&mut app, &other).is_some());
    app.ask(RECENT);
    see(&mut app, "\nrecents card ");
    assert_eq!(card(&mut app), ["Second look | Orbit", "* First look | Comet · studio"]);
    key(&mut app, 0x24, 0, "\r");
    until(|| agent_row(&mut app, &other).is_some_and(|row| row.contains(" front ")));
    // From there this one is the one before.
    hold(&mut app, true);
    app.ask(RECENT);
    app.ask(RECENT);
    app.ask(RECENT);
    let name = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
    assert_eq!(card(&mut app), ["First look | Comet".to_owned(), format!("* Second look | Orbit · {name}")]);
    hold(&mut app, false);
    until(|| agent_row(&mut app, &one).is_some_and(|row| row.contains(" front ")));
}

#[test]
fn a_window_of_its_own_leads_to_those_of_the_main_one() {
    let host = Client::new();
    let (mut app, [first, ..]) = three(&host);
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        hold(app, true);
        app.ask(RECENT);
        until(|| card(app).len() == 3);
        let chosen = |app: &mut App| card(app).contains(&"* First look | Atlas".to_owned());
        for _ in 0..3 {
            if !chosen(app) {
                app.ask(RECENT);
            }
        }
        assert!(chosen(app), "{}", app.scene());
        hold(app, false);
    });
    let main = numbers(&mut app)[0];
    comes_forward(&mut app, main, &first);
    within(&mut app, own, |app| assert_eq!(card(app), [""; 0]));
}
