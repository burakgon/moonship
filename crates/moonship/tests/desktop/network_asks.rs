//! What an agent asks a person to allow, in the window they work in: the real
//! command asks from a Terminal of here, and the card's answer, a phone's or
//! the map's makes the change.
use super::computers_card::{line, says};
use super::*;
use crate::network::{Asks, PHONE, Phone, SECOND, pair, question};
use std::io::Write;

const ESCAPE: u16 = 0x35;
const TAB: u16 = 0x30;

fn window(here: &Client) -> App {
    let mut app = App::start(here, &["app", "--control"]);
    app.ask("resize 1280 860");
    app
}

/// Waits until the card asks this, and no answer of it has the ring.
#[track_caller]
fn asks_for(app: &mut App, words: &str) {
    says(app, "network-ask card", &format!(" none {words}?"));
}

fn has_card(app: &mut App) -> bool {
    app.scene().contains("\nnetwork-ask card ")
}

#[test]
fn an_agents_question_leaves_the_keys_to_a_terminal_and_is_allowed_by_a_press_on_it() {
    let pair = pair();
    let phone = Phone::ssh(&pair.here, PHONE);
    phone.says("");
    let mut app = window(&pair.here);
    let asks = Asks::of(&pair.here, "network connect 'iPhone 17 Pro' studio");
    asks_for(&mut app, "Connect iPhone 17 Pro with studio");
    let scene = app.scene();
    assert!(scene.contains("\nnetwork-ask-says Plain A program asks for it") && scene.contains(" new | studio\n"), "{scene}");
    // It stands at the window's right edge, under the tabs: in pixels, two
    // for a point.
    let card: Vec<i32> = line(&mut app, "network-ask card").split(' ').skip(2).map_while(|n| n.parse().ok()).collect();
    assert!(card[0] > 1280 && card[0] + card[2] == 2 * (1280 - 12) && card[1] > 60, "{card:?}");

    // All that is typed is the Terminal's, Return and Esc with it.
    // -v, as an Esc that comes back bare takes the next letter with it.
    let id = pair.here.ok(&["open", "--", "cat", "-v"]);
    let id = id.trim();
    until(|| app.scene().contains(&format!("\ntab {id} ")));
    app.click(&format!("tab {id}"));
    until(|| app.scene().contains(&format!("\npane {id} ")));
    let typed = |words: &str| pair.here.ok(&["read", id]).matches(words).count() == 2;
    app.ask("commit hello");
    for key in ["24 0 0d 0d 0d", "35 0 1b 1b 1b", "24 0 0d 0d 0d"] {
        app.ask(&format!("key down {key}"));
    }
    until(|| typed("hello") && pair.here.ok(&["read", id]).contains("^["));
    asks_for(&mut app, "Connect iPhone 17 Pro with studio");
    // A press on it and Tab lead to an answer, and not to the one that
    // allows. A letter is the Terminal's all the same, and Return after it.
    app.click("network-ask card");
    send_key(&mut app, TAB, 0);
    says(&mut app, "network-ask card", " decline Connect ");
    app.ask("commit x");
    asks_for(&mut app, "Connect iPhone 17 Pro with studio");
    app.ask("key down 24 0 0d 0d 0d");
    until(|| typed("x"));
    // So is Return after a press on it alone.
    app.ask("commit y");
    app.click("network-ask card");
    app.ask("key down 24 0 0d 0d 0d");
    until(|| typed("y"));
    assert!(asks.waits());

    app.click("network-ask allow");
    assert_eq!(asks.ends(), "iPhone 17 Pro has studio now.\nexit 0\n");
    assert!(!has_card(&mut app));
}

#[test]
fn questions_come_one_after_the_other_and_one_put_away_waits_on_the_map() {
    let pair = pair();
    let (phone, second) = (Phone::ssh(&pair.here, PHONE), Phone::ssh(&pair.here, SECOND));
    phone.says("");
    // The second of its model is the one that came later, by the second.
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    second.says("");
    let mut app = window(&pair.here);
    app.ask("settings general");
    let first = Asks::of(&pair.here, "network connect 'iPhone 17 Pro' studio");
    let (id, _) = question(&phone);
    let waits = Asks::of(&pair.here, "network connect 'iPhone 17 Pro 2' studio");
    until(|| phone.says("").matches(r#""adds":["#).count() == 2);
    let last = Asks::of(&pair.here, "network connect 'iPhone 17 Pro' --all");
    until(|| phone.says("").matches(r#""adds":["#).count() == 3);
    // The oldest first; and it goes where a phone was faster.
    asks_for(&mut app, "Connect iPhone 17 Pro with studio");
    phone.says(&format!(r#"{{"answer":{id},"yes":false}}"#));
    assert!(first.ends().contains("A person said no."));
    asks_for(&mut app, "Connect iPhone 17 Pro 2 with studio");
    // Put away, it is not answered. The next one comes where it stood, in
    // the same moment: a press there answers nothing yet. Both lines go in
    // one write, which the window obeys in one turn.
    app.click("network-ask card");
    let lines: String = ["click-on network-ask away", "click-on network-ask allow"].map(|command| app.line(command)).concat();
    app.child.stdin.as_mut().unwrap().write_all(lines.as_bytes()).unwrap();
    let [away, allow] = [(); 2].map(|()| app.answers.recv_timeout(PATIENCE).unwrap());
    assert!(away.starts_with("ok") && allow.contains("another came to its place"), "{away} {allow}");
    asks_for(&mut app, "Connect iPhone 17 Pro with all computers: studio");
    says(&mut app, "network-ask-says", "Plain Computers you add later come too.");
    // Where nobody types, Esc puts it away before it closes what is under
    // it.
    send_key(&mut app, ESCAPE, 0);
    assert!(!has_card(&mut app) && app.scene().contains("\nsetting card "), "{}", app.scene());
    assert!(waits.waits() && last.waits());

    // The map has both still, with the same two answers, and no card says
    // it a second time there.
    app.ask("settings computers-and-phones");
    says(&mut app, "map-bar", " | A program asks: Connect iPhone 17 Pro 2 with studio.");
    // They count once they have stood there for a moment.
    until(|| {
        let scene = app.scene();
        if !scene.lines().any(|line| line.starts_with("map-bar ") && line.contains("iPhone 17 Pro 2 with")) {
            return true;
        }
        let button = scene.lines().filter_map(|line| line.strip_prefix("map-button ")).find(|line| line.ends_with(" | Don’t Allow")).unwrap();
        let n: Vec<i32> = button.split(' ').skip(1).map_while(|n| n.parse().ok()).collect();
        for kind in ["down", "up"] {
            app.ask(&format!("mouse {kind} 0 {} {}", n[0] + n[2] / 2, n[1] + n[3] / 2));
        }
        false
    });
    assert!(waits.ends().contains("A person said no."));
    says(&mut app, "map-bar", " | A program asks: Connect iPhone 17 Pro with all computers: studio.");
    assert!(last.waits() && !has_card(&mut app));
}
