//! What opens once the person is done with the conversation in front.
use super::closing::{press_offer, toasts};
use super::list::a_second_later;
use super::own_window::main_window;
use super::talking::{COMMAND, SHIFT, answer_of, approval, play, press};
use super::*;
use std::time::{Duration, Instant};

const DONE: &str = "command 300";
const SNOOZE: &str = "command 301";

/// A conversation at rest in a project, begun after all before it.
pub(super) fn talk(host: &Client, folder: &str, name: &str) -> String {
    let id = agent_in(host, folder, &[("idle", "Ready", name), ("blocked:kind=question", "Which port?", name)]);
    a_second_later();
    id
}

/// As long as whoever means Done for the next one as well takes at least.
fn a_breath_later() {
    std::thread::sleep(Duration::from_millis(600));
}

/// The conversations of the list, from its top.
fn talks(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|line| line.strip_prefix("agent ")?.split(' ').next()).map(str::to_owned).collect()
}

/// Once the one in front is done with, the next below comes in front, and
/// with Undo the one before again. Another row put away moves nothing, nor
/// does one that is refused.
#[test]
fn done_leads_on_to_the_conversation_below_and_undo_leads_back() {
    let host = Client::new();
    let (first, second, third) = (talk(&host, "Atlas", "First look"), talk(&host, "Orbit", "Second look"), talk(&host, "Orbit", "Third look"));
    let mut app = main_window(&host, &third);
    until(|| talks(&mut app) == [&third, &second, &first].map(|id| format!("local.{id}")));
    app.ask(DONE);
    see(&mut app, &format!("\npane {second} "));
    assert_eq!(toasts(&mut app), ["Marked Third look as Done | Undo"]);
    press_offer(&mut app);
    see(&mut app, &format!("\npane {third} "));
    until(|| talks(&mut app).len() == 3);
    // One that is not in front goes without a word more.
    app.menu_of(&format!("agent local.{first}"));
    app.choose("Mark as Done");
    until(|| talks(&mut app).len() == 2);
    app.still();
    assert!(app.scene().contains(&format!("\npane {third} ")), "{}", app.scene());
    // Snoozed it is the same; under the last there is none, so the one above.
    app.click(&format!("agent local.{second}"));
    see(&mut app, &format!("\npane {second} "));
    app.ask(SNOOZE);
    until(|| app.menu().first().is_some_and(|item| item.starts_with("In 1 Hour")));
    let hour = app.menu()[0].clone();
    app.choose(&hour);
    see(&mut app, &format!("\npane {third} "));
    // And where none is left, it stays in front.
    a_breath_later();
    app.ask(DONE);
    until(|| talks(&mut app).is_empty());
    app.still();
    assert!(app.scene().contains(&format!("\npane {third} ")), "{}", app.scene());
}

/// Whoever waits for the person is first, wherever the row stands; but not
/// one they snoozed. In the settings it is turned off.
#[test]
fn done_leads_to_who_waits_first_and_nowhere_once_it_is_turned_off() {
    let host = Client::new();
    let (first, second, third) = (talk(&host, "Atlas", "First look"), talk(&host, "Orbit", "Second look"), talk(&host, "Orbit", "Third look"));
    let mut app = main_window(&host, &third);
    until(|| talks(&mut app).len() == 3);
    host.ok(&["write", &first, "\r"]);
    agent_reads(&mut app, &format!("local.{first}"), "waiting back now First look | Which port?");
    app.click(&format!("agent local.{third}"));
    see(&mut app, &format!("\npane {third} "));
    app.ask(DONE);
    see(&mut app, &format!("\npane {first} "));
    // It asks, and is not put away: nothing moves.
    a_breath_later();
    app.ask(DONE);
    until(|| toasts(&mut app).iter().any(|toast| toast.contains("asks")));
    app.still();
    assert!(app.scene().contains(&format!("\npane {first} ")), "{}", app.scene());
    app.ask("settings general");
    app.click("setting next-after-done");
    until(|| std::fs::read_to_string(host.0.join("config/settings")).is_ok_and(|file| file.contains("\nnext-after-done = off\n")));
    until(|| app.scene().lines().any(|line| line.starts_with("setting next-after-done ") && line.ends_with(" off")));
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nsetting card "));
    app.click(&format!("agent local.{second}"));
    see(&mut app, &format!("\npane {second} "));
    app.ask(DONE);
    until(|| talks(&mut app) == [format!("local.{first}")]);
    app.still();
    assert!(app.scene().contains(&format!("\npane {second} ")), "{}", app.scene());
}

/// On another computer too, and back from there.
#[test]
fn done_leads_to_who_waits_on_another_computer_and_undo_back_to_this_one() {
    let pair = Pair::new();
    let (here, there) = (talk(&pair.here, "Orbit", "Second look"), talk(&pair.there, "Comet", "First look"));
    let mut app = main_window(&pair.here, &here);
    let (one, other) = (format!("local.{here}"), format!("studio.{there}"));
    until(|| agent_row(&mut app, &other).is_some());
    pair.there.ok(&["write", &there, "\r"]);
    agent_reads(&mut app, &other, "waiting back now First look | Which port?");
    app.ask(DONE);
    agent_reads(&mut app, &other, "waiting front now First look | Which port?");
    assert_eq!(talks(&mut app), std::slice::from_ref(&other));
    press_offer(&mut app);
    agent_reads(&mut app, &one, "quiet front now Second look | Ready");
    agent_reads(&mut app, &other, "waiting back now First look | Which port?");
}

/// While another computer still thinks about Done, whatever its person begins
/// to write there keeps them there, or the rest of it would go to whoever comes
/// next. With nothing begun it leads on once the answer is there.
#[test]
fn words_begun_before_a_computer_said_yes_to_done_keep_their_person_there() {
    let pair = Pair::new();
    let (here, there) = (talk(&pair.here, "Orbit", "Second look"), talk(&pair.there, "Comet", "First look"));
    let mut app = main_window(&pair.here, &here);
    let (one, other) = (format!("local.{here}"), format!("studio.{there}"));
    until(|| agent_row(&mut app, &other).is_some());
    app.click(&format!("agent {other}"));
    agent_reads(&mut app, &other, "quiet front now First look | Ready");
    let thinks = pause_core(&pair.there);
    app.ask(DONE);
    app.still();
    press(&mut app, 0x0, 0, ["a", "a", "A"]);
    drop(thinks);
    until(|| talks(&mut app) == [one.clone()]);
    app.still();
    agent_reads(&mut app, &one, "quiet back now Second look | Ready");
    // Back in the list, and once more.
    a_breath_later();
    app.ask(DONE);
    until(|| talks(&mut app).len() == 2);
    let thinks = pause_core(&pair.there);
    app.ask(DONE);
    app.still();
    agent_reads(&mut app, &one, "quiet back now Second look | Ready");
    drop(thinks);
    agent_reads(&mut app, &one, "quiet front now Second look | Ready");
}

/// Whoever is led on may be in the middle of a word: a question that waits
/// there takes no key at once, as one that comes while they write.
#[test]
fn a_question_that_done_leads_to_takes_no_key_at_once() {
    let host = Client::new();
    let asks = play(&host, &approval(0));
    let first = talk(&host, "Atlas", "First look");
    let mut app = main_window(&host, &asks);
    app.ask("focus in");
    let card = |app: &mut App| app.scene().lines().find(|line| line.starts_with("talk-ask i3 ")).map(str::to_owned);
    // It stood there for long, and would take one.
    until(|| card(&mut app).is_some_and(|card| card.ends_with(" guarded false")));
    app.click(&format!("agent local.{first}"));
    see(&mut app, &format!("\npane {first} "));
    app.ask(DONE);
    let deadline = patience();
    let came = loop {
        if let Some(card) = card(&mut app) {
            break card;
        }
        assert!(Instant::now() < deadline, "{}", app.scene());
    };
    assert!(came.ends_with(" guarded true"), "{came}");
    until(|| card(&mut app).is_some_and(|card| card.ends_with(" guarded false")));
    assert!(answer_of(&host, &asks, "i3").is_none());
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    until(|| answer_of(&host, &asks, "i3").is_some());
}

/// The key held a moment too long is done with one conversation, and so are two
/// presses in one breath. Neither brings back what it put away.
#[test]
fn done_held_down_or_pressed_twice_is_done_with_one() {
    let host = Client::new();
    let ids = ["First look", "Second look", "Third look", "Fourth look"].map(|name| talk(&host, "Orbit", name));
    let mut app = main_window(&host, &ids[3]);
    until(|| talks(&mut app).len() == 4);
    let key = |app: &mut App, kind: &str| app.ask(&format!("key {kind} 1 {:x} 53 73 53", COMMAND | SHIFT));
    key(&mut app, "down");
    // For so long a hand rests on it.
    let held = Instant::now() + Duration::from_millis(900);
    while Instant::now() < held {
        std::thread::sleep(Duration::from_millis(60));
        key(&mut app, "repeat");
    }
    key(&mut app, "up");
    see(&mut app, &format!("\npane {} ", ids[2]));
    app.still();
    assert_eq!(talks(&mut app).len(), 3);
    a_breath_later();
    app.ask(DONE);
    app.ask(DONE);
    see(&mut app, &format!("\npane {} ", ids[1]));
    app.still();
    assert_eq!(talks(&mut app).len(), 2);
    a_breath_later();
    app.ask(DONE);
    see(&mut app, &format!("\npane {} ", ids[0]));
    until(|| talks(&mut app).len() == 1);
}
