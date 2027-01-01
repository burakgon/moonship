//! The page of the computers and phones in a window: what a press, the keys
//! and a line drawn by hand do on its map; what it says where a change is
//! refused or a phone goes elsewhere; the card that connects a phone; and
//! what a phone may do here. The network is one that is only in memory, and
//! a folder answers in the place of Moonship's own way for phones: nothing
//! of the user's is asked, changed or dialed.
use super::computers_card::{line, says};
use super::*;

const ESCAPE: u16 = 0x35;
const RETURN: u16 = 0x24;
const TAB: u16 = 0x30;
const SPACE: u16 = 0x31;
const LEFT: u16 = 0x7b;
const DOWN: u16 = 0x7d;

/// The first phone of a network that is only in memory, and the second.
const PRO: &str = "phone:0000000000000000000000000000a000";
const PAD: &str = "phone:0000000000000000000000000000a001";

/// Has the network be another one.
fn become_(host: &Client, word: &str) {
    std::fs::write(host.0.join("network"), word).unwrap();
}

/// A window with the page in front, on the network of that word.
fn page(host: &Client, word: &str) -> App {
    page_with(host, word, |_| {})
}

fn page_with(host: &Client, word: &str, more: impl FnOnce(&mut std::process::Command)) -> App {
    become_(host, word);
    let mut command = host.command(&["app", "--control"]);
    command.env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TEST_NETWORK", host.0.join("network"));
    more(&mut command);
    let mut app = App::launch(&mut command);
    app.ask("resize 1280 900");
    app.ask("settings computers-and-phones");
    see(&mut app, "\nmap-device here ");
    app
}

/// Scrolls the page until what has this name can be pressed. A row that is
/// out of sight is not told of: it is looked for further down.
#[track_caller]
pub(super) fn reach(app: &mut App, name: &str) {
    until(|| {
        let scene = app.scene();
        let place = |name: &str| {
            let line = scene.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(' '))?;
            let n: Vec<i32> = line.split(' ').map_while(|n| n.parse().ok()).collect();
            n.first_chunk::<4>().copied()
        };
        let Some([left, top, width, tall]) = place("computers card") else { return false };
        let center = top + tall / 2;
        let middle = place(name).map_or(i32::MAX, |[_, y, _, height]| y + height / 2);
        // The page's head stays over what goes by under it.
        let seen = (top + tall / 6..top + tall - 12).contains(&middle);
        if !seen {
            app.ask(&format!("wheel {} {center} {}", left + width * 3 / 4, if middle > center { -2 } else { 2 }));
            app.still();
        }
        seen
    });
}

fn bar(app: &mut App) -> String {
    line(app, "map-bar").split_once(" | ").unwrap().1.to_owned()
}

#[track_caller]
fn bar_says(app: &mut App, words: &str) {
    says(app, "map-bar", &format!(" | {words}"));
}

/// The words on the bar's buttons, the main one last.
fn offers(app: &mut App) -> Vec<String> {
    app.scene().lines().filter(|line| line.starts_with("map-button ")).map(|line| line.split_once(" | ").unwrap().1.to_owned()).collect()
}

/// Presses the bar's button with these words.
#[track_caller]
fn press(app: &mut App, words: &str) {
    let mut n = String::new();
    until(|| {
        let scene = app.scene();
        let line = scene.lines().filter_map(|line| line.strip_prefix("map-button ")).find(|line| line.ends_with(&format!(" | {words}")));
        n = line.and_then(|line| line.split(' ').next()).unwrap_or_default().to_owned();
        !n.is_empty()
    });
    app.click(&format!("map-button {n}"));
}

/// How the line between these two is drawn; none where there is none.
fn drawn(app: &mut App, one: &str, other: &str) -> Option<String> {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix(&format!("map-line {one} {other} ")))?;
    line.split(' ').nth(2).map(str::to_owned)
}

fn badge(app: &mut App, of: &str) -> Option<String> {
    let scene = app.scene();
    scene.lines().find(|line| line.starts_with(&format!("map-badge {of} ")))?.split(' ').next_back().map(str::to_owned)
}

/// The middle of a device's tile.
fn middle(app: &mut App, of: &str) -> (i32, i32) {
    let line = line(app, &format!("map-device {of}"));
    let n: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    (n[0] + n[2] / 2, n[1] + n[3] / 2)
}

#[test]
fn a_plus_on_the_map_connects_and_only_the_tick_itself_takes_it_back() {
    let host = Client::new();
    let mut app = page(&host, "half");
    // Nothing is chosen: no tick, no plus.
    assert!(!app.scene().contains("\nmap-badge "), "{}", app.scene());
    app.click(&format!("map-device {PRO}"));
    bar_says(&mut app, "iPhone 17 Pro has 2 of 4 computers.");
    assert_eq!(["here", "computer:studio", "computer:mac-mini", "computer:pc"].map(|of| badge(&mut app, of).unwrap_or_default()), ["firm", "ticked", "free", "free"]);
    assert_eq!(badge(&mut app, PAD), None, "two phones are never connected");
    // A plus: anywhere on its device.
    app.click("map-device computer:pc");
    bar_says(&mut app, "iPhone 17 Pro has 3 of 4 computers.");
    assert_eq!(drawn(&mut app, PRO, "computer:pc").as_deref(), Some("idle"));
    // What is connected is shown by a press on it, and stays.
    app.click("map-device computer:studio");
    bar_says(&mut app, "studio is connected with this ");
    assert_eq!(drawn(&mut app, PRO, "computer:studio").as_deref(), Some("used"));
    app.click(&format!("map-device {PRO}"));
    bar_says(&mut app, "iPhone 17 Pro has 3 of 4 computers.");
    // The tick itself takes it back.
    app.click("map-badge computer:studio");
    bar_says(&mut app, "iPhone 17 Pro has 2 of 4 computers.");
    assert_eq!(drawn(&mut app, PRO, "computer:studio"), None);
    // The one with this computer goes only with the phone, and says so.
    app.click("map-badge here");
    says(&mut app, "map-bar", "Remove… takes both away.");
    assert!(drawn(&mut app, PRO, "here").is_some());
    // All of them with one press, and then there is none to offer.
    app.click("map-badge here");
    press(&mut app, "Connect All");
    bar_says(&mut app, "iPhone 17 Pro has all 4 computers.");
    assert_eq!(offers(&mut app), ["Remove…", "Rename…"]);
    // It is so once the network has it, not only for the moment.
    std::thread::sleep(std::time::Duration::from_secs(5));
    assert_eq!(bar(&mut app), "iPhone 17 Pro has all 4 computers.");
}

#[test]
fn everything_is_offered_only_for_phones_of_which_nobody_said_what_they_are_to_have() {
    let host = Client::new();
    let mut app = page(&host, "half");
    // Somebody left these two without some computers: that is said, once,
    // and nobody is asked to change it.
    says(&mut app, "map-bar", " quiet | iPhone 17 Pro and iPad Air do not have all 4 computers.");
    assert!(offers(&mut app).is_empty(), "{}", app.scene());
    become_(&host, "undecided");
    until(|| offers(&mut app) == ["Connect All"]);
    press(&mut app, "Connect All");
    says(&mut app, "map-bar", " quiet | Every phone has all 4 computers.");
    assert!(offers(&mut app).is_empty() && drawn(&mut app, PAD, "computer:pc").as_deref() == Some("idle"), "{}", app.scene());
}

#[test]
fn a_line_drawn_by_hand_connects_and_one_let_go_in_the_air_does_nothing() {
    let host = Client::new();
    let mut app = page(&host, "half");
    let ((from_x, from_y), (to_x, to_y)) = (middle(&mut app, PRO), middle(&mut app, "computer:pc"));
    let between = (f64::from(from_x + to_x) / 2., f64::from(from_y + to_y) / 2.);
    app.ask(&format!("mouse down 0 {from_x} {from_y}"));
    app.ask(&format!("mouse drag 0 {} {}", between.0, between.1));
    // Who would take it is seen as soon as it is in the hand, and there is
    // nothing else to press meanwhile.
    assert_eq!((badge(&mut app, "computer:pc").as_deref(), badge(&mut app, "computer:studio").as_deref()), (Some("free"), Some("ticked")));
    assert!(offers(&mut app).is_empty(), "{}", app.scene());
    app.ask(&format!("mouse up 0 {} {}", between.0, between.1));
    assert_eq!(drawn(&mut app, PRO, "computer:pc"), None);
    // Over the one that takes it the bar says what letting go does.
    app.ask(&format!("mouse down 0 {from_x} {from_y}"));
    app.ask(&format!("mouse drag 0 {} {}", between.0, between.1));
    app.ask(&format!("mouse drag 0 {to_x} {to_y}"));
    bar_says(&mut app, "Connect iPhone 17 Pro with pc.");
    app.ask(&format!("mouse up 0 {to_x} {to_y}"));
    until(|| drawn(&mut app, PRO, "computer:pc").as_deref() == Some("idle"));
}

#[test]
fn a_change_that_is_refused_is_said_on_the_page_and_the_map_shows_what_is() {
    let host = Client::new();
    let mut app = page(&host, "half!");
    app.click(&format!("map-device {PRO}"));
    bar_says(&mut app, "iPhone 17 Pro has 2 of 4 computers.");
    app.click("map-badge computer:pc");
    says(&mut app, "map-bar", " wrong | studio did not answer. Turn it on, then try again.");
    assert_eq!(drawn(&mut app, PRO, "computer:pc"), None);
    // It is read, and with the next press it is over.
    send_key(&mut app, ESCAPE, 0);
    bar_says(&mut app, "iPhone 17 Pro has 2 of 4 computers.");
    assert!(app.scene().contains("\nsetting card "), "Esc let go of what was said, not of the page");
}

#[test]
fn a_phone_that_goes_elsewhere_while_it_is_chosen_goes_from_the_map_and_is_said_to() {
    let host = Client::new();
    let mut app = page(&host, "4+2");
    app.click(&format!("map-device {PAD}"));
    bar_says(&mut app, "iPad Air has all 4 computers.");
    become_(&host, "4+1");
    bar_says(&mut app, "iPad Air is no longer connected.");
    let scene = app.scene();
    assert!(!scene.contains(&format!("\nmap-device {PAD} ")) && !scene.contains(&format!("\ncomputers-held {PAD} ")), "{scene}");
    assert!(offers(&mut app).is_empty());
}

#[test]
fn phones_that_could_not_be_read_are_never_said_to_be_none() {
    let host = Client::new();
    let mut app = page(&host, "unread");
    says(&mut app, "computers-phones-says", " wrong What this Mac knows of its phones could not be read.");
    // Once is enough: under the map there is nothing then, and nothing is
    // offered.
    assert!(line(&mut app, "map-bar").trim_end().ends_with(" quiet |"), "{}", app.scene());
    assert!(offers(&mut app).is_empty() && !app.scene().contains("\nmap-more "), "{}", app.scene());
}

#[test]
fn a_phone_is_removed_only_once_a_person_said_so() {
    let host = Client::new();
    let mut app = page(&host, "4+2");
    app.click(&format!("map-device {PAD}"));
    press(&mut app, "Remove…");
    see(&mut app, "\nremove-phone card ");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nremove-phone card "));
    assert!(app.scene().contains(&format!("\nmap-device {PAD} ")));
    assert!(line(&mut app, &format!("computers-held {PAD}")).ends_with(" | iPad Air | Last seen yesterday"));
    // From its row it is the same question.
    reach(&mut app, &format!("computers-held-remove {PAD}"));
    app.click(&format!("computers-held-remove {PAD}"));
    see(&mut app, "\nremove-phone card ");
    app.click("remove-phone remove");
    until(|| !app.scene().contains(&format!("\nmap-device {PAD} ")));
    let scene = app.scene();
    assert!(!scene.contains(&format!("\ncomputers-held {PAD} ")) && scene.contains(&format!("\nmap-device {PRO} ")), "{scene}");
}

#[test]
fn a_phone_is_given_a_name_on_the_map() {
    let host = Client::new();
    let mut app = page(&host, "4+2");
    reach(&mut app, &format!("computers-held-rename {PRO}"));
    app.click(&format!("computers-held-rename {PRO}"));
    see(&mut app, "\nmap-field ");
    // Esc leaves it as it was.
    app.ask("command 21");
    app.ask("commit Nobody");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nmap-field "));
    assert!(line(&mut app, &format!("map-device {PRO}")).contains(" | iPhone 17 Pro | "));
    press(&mut app, "Rename…");
    see(&mut app, "\nmap-field ");
    app.ask("command 21");
    app.ask("commit Çağrı’s Phone");
    send_key(&mut app, RETURN, 0);
    says(&mut app, &format!("map-device {PRO}"), " | Çağrı’s Phone | ");
    assert!(line(&mut app, &format!("computers-held {PRO}")).contains(" | Çağrı’s Phone | "));
}

#[test]
fn the_map_is_worked_by_the_keys_alone_and_escape_goes_back_one_step_at_a_time() {
    let host = Client::new();
    let mut app = page(&host, "half");
    let has_keys = |app: &mut App, of: &str| line(app, &format!("map-device {of}")).split(" | ").next().unwrap().ends_with(" focus");
    let mut stops = 0;
    while !has_keys(&mut app, "here") {
        send_key(&mut app, TAB, 0);
        stops += 1;
        assert!(stops < 12, "the keys never came to the map: {}", app.scene());
    }
    // Down to a phone, which the space bar chooses; up again to a computer
    // that it has not: the space bar connects the two.
    send_key(&mut app, DOWN, 0);
    if !has_keys(&mut app, PRO) {
        send_key(&mut app, LEFT, 0);
    }
    assert!(has_keys(&mut app, PRO), "{}", app.scene());
    send_key(&mut app, SPACE, 0);
    bar_says(&mut app, "iPhone 17 Pro has 2 of 4 computers.");
    // Return presses what the bar is there for.
    send_key(&mut app, RETURN, 0);
    bar_says(&mut app, "iPhone 17 Pro has all 4 computers.");
    send_key(&mut app, ESCAPE, 0);
    says(&mut app, "map-bar", " quiet | ");
    assert!(app.scene().contains("\nsetting card "));
}

#[test]
fn what_an_agent_asks_for_is_allowed_by_a_press_and_not_by_a_stray_return() {
    let host = Client::new();
    let mut app = page(&host, "asked");
    bar_says(&mut app, "Claude Code asks: Connect iPhone 17 Pro with studio, mac-mini and pc.");
    assert_eq!(offers(&mut app), ["Don’t Allow", "Allow"]);
    assert_eq!(drawn(&mut app, PRO, "computer:pc").as_deref(), Some("asked"));
    app.click(&format!("map-device {PRO}"));
    send_key(&mut app, ESCAPE, 0);
    bar_says(&mut app, "Claude Code asks: ");
    send_key(&mut app, RETURN, 0);
    assert_eq!(drawn(&mut app, PRO, "computer:pc").as_deref(), Some("asked"));
    // A press counts once the answers have stood there for a moment.
    until(|| {
        if offers(&mut app).last().is_some_and(|words| words == "Allow") {
            press(&mut app, "Allow");
        }
        drawn(&mut app, PRO, "computer:pc").as_deref() == Some("idle")
    });
}

/// The folder that answers in the place of Moonship's own way for phones.
struct Direct(std::path::PathBuf);

impl Direct {
    fn new(host: &Client) -> Self {
        let folder = host.0.join("direct");
        std::fs::create_dir_all(&folder).unwrap();
        let direct = Self(folder);
        direct.settings("");
        direct
    }

    /// Written whole at once: the window looks several times a second.
    fn put(&self, name: &str, words: &str) {
        let beside = self.0.join(format!("{name}.new"));
        std::fs::write(&beside, words).unwrap();
        std::fs::rename(&beside, self.0.join(name)).unwrap();
    }

    fn stage(&self, words: &str) {
        self.put("joining", words);
    }

    fn settings(&self, more: &str) {
        self.put(
            "settings",
            &format!(
                r#"{{"on":true,"elsewhere":false,"port":47761,"networks":[{{"address":"local","here":true,"interface":"","kind":"local","on":true}},{{"address":"tailscale","here":true,"interface":"","kind":"tailscale","on":false}}],"announce":true,"screens":false,"screens_allowed":"unasked","input":false,"input_allowed":"unasked","web":true,"tailscale_list":true{more}}}"#
            ),
        );
    }

    /// What was asked, but for the looks.
    fn asked(&self) -> String {
        std::fs::read_to_string(self.0.join("asked")).unwrap_or_default()
    }

    fn page(&self, host: &Client, word: &str) -> App {
        page_with(host, word, |command| {
            command.env("MOONSHIP_TEST_DIRECT", &self.0);
        })
    }
}

const SHOWS: &str = r#"{"stage":"shows","code":"moonship-pair:made-up","until":4102444800,"over":"192.0.2.7","networks":[{"address":"192.0.2.7","here":true,"interface":"en0","kind":"local","on":true},{"address":"198.51.100.5","here":true,"interface":"utun4","kind":"tailscale","on":true}]}"#;

#[test]
fn a_phone_is_connected_with_a_code_and_digits_and_stands_on_the_map_with_all_computers() {
    let host = Client::new();
    let direct = Direct::new(&host);
    direct.stage(r#"{"stage":"preparing"}"#);
    let mut app = direct.page(&host, "no-phone");
    app.click("computers-phone");
    says(&mut app, "computers card", " phone making");
    direct.stage(SHOWS);
    see(&mut app, "\ncomputers-code ");
    let scene = app.scene();
    assert!(!scene.contains("192.0.2.") && !scene.contains("moonship-pair"), "{scene}");
    assert_eq!(app.menu_from("computers-network"), ["Local network", "Tailscale"]);
    app.choose("Tailscale");
    until(|| direct.asked().contains(r#""over":"198.51.100.5""#));
    // A phone has read it.
    direct.stage(r#"{"stage":"compares","digits":"482913","who":{"name":"iPhone 17 Pro","kind":"phone"}}"#);
    says(&mut app, "computers card", " phone compare");
    assert!(line(&mut app, "computers-digits").ends_with(" 482913"));
    says(&mut app, "computers-also", " 3 | Also my 3 other computers");
    // A Return that was meant for something else lets nobody in, and a press
    // beside the card sends nobody away.
    send_key(&mut app, RETURN, 0);
    app.ask("mouse down 0 4 4");
    app.ask("mouse up 0 4 4");
    says(&mut app, "computers card", " phone compare");
    assert!(!direct.asked().contains("answer") && !direct.asked().contains(r#""do":"end""#), "{}", direct.asked());
    app.click("computers-main");
    until(|| direct.asked().contains(r#""do":"answer""#));
    assert!(direct.asked().contains(r#""digits":"482913""#));
    direct.stage(r#"{"stage":"joins"}"#);
    says(&mut app, "computers card", " phone joining");
    // It is in: the card goes, and the phone stands on the map, chosen, with
    // every computer.
    become_(&host, "missing");
    direct.stage(r#"{"stage":"done","phone":"0000000000000000000000000000a0000000000000000000000000000000beef"}"#);
    until(|| app.scene().contains(&format!("\nmap-device {PRO} ")));
    bar_says(&mut app, "iPhone 17 Pro has all 4 computers.");
    says(&mut app, &format!("map-device {PRO}"), " chosen");
}

#[test]
fn a_phone_can_be_given_some_computers_or_none() {
    let host = Client::new();
    let direct = Direct::new(&host);
    direct.stage(r#"{"stage":"compares","digits":"482913","who":{"name":"iPhone 17 Pro","kind":"phone"}}"#);
    let mut app = direct.page(&host, "no-phone");
    app.click("computers-phone");
    says(&mut app, "computers card", " phone compare");
    app.click("computers-choose");
    let ones = |app: &mut App| app.scene().lines().filter(|line| line.starts_with("computers-one ")).map(str::to_owned).collect::<Vec<_>>();
    until(|| ones(&mut app).len() == 3);
    // The second is left out, by keys: whatever has them shows it.
    let r = ones(&mut app)[1].split(' ').skip(1).take(4).map(|n| n.parse::<i32>().unwrap()).collect::<Vec<_>>();
    app.ask(&format!("mouse down 0 {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2));
    app.ask(&format!("mouse up 0 {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2));
    until(|| ones(&mut app)[1].contains(" off "));
    app.click("computers-main");
    until(|| direct.asked().contains(r#""do":"answer""#));
    become_(&host, "missing");
    direct.stage(r#"{"stage":"done","phone":"0000000000000000000000000000a0000000000000000000000000000000beef"}"#);
    until(|| app.scene().contains(&format!("\nmap-device {PRO} ")));
    bar_says(&mut app, "iPhone 17 Pro has 3 of 4 computers.");
    assert_eq!(drawn(&mut app, PRO, "computer:mac-mini"), None);
}

#[test]
fn a_card_that_cannot_connect_a_phone_says_why_and_leads_on() {
    let host = Client::new();
    let direct = Direct::new(&host);
    direct.stage(r#"{"stage":"off"}"#);
    let mut app = direct.page(&host, "no-phone");
    app.click("computers-phone");
    says(&mut app, "computers card", " phone-help");
    says(&mut app, "computers-main", " Turn On");
    app.click("computers-main");
    until(|| direct.asked().contains(r#""on":true"#));
    // Told before the press, the card would go on without one.
    direct.stage(SHOWS);
    see(&mut app, "\ncomputers-code ");
    // Nobody read the code for a long time: it is made anew a few times,
    // and then a person says when to go on.
    direct.stage(r#"{"stage":"expired"}"#);
    says(&mut app, "computers card", " phone-help");
    let codes = || direct.asked().matches(r#""do":"begin""#).count();
    let made = codes();
    assert!((3..12).contains(&made), "{made}");
    app.click("computers-main");
    until(|| codes() > made);
    direct.stage(SHOWS);
    see(&mut app, "\ncomputers-code ");
    // Esc leaves the card, and the code holds no longer.
    send_key(&mut app, ESCAPE, 0);
    says(&mut app, "computers card", " list");
    until(|| direct.asked().ends_with("{\"do\":\"end\"}\n"));
    // Another Moonship has the phones: there is nothing to press here.
    direct.stage(r#"{"stage":"elsewhere"}"#);
    app.click("computers-phone");
    says(&mut app, "computers-says", "Another Moonship is open");
    assert!(!app.scene().contains("\ncomputers-main "), "{}", app.scene());
}

#[test]
fn what_a_phone_may_do_here_is_a_switch_each_and_holds_at_once() {
    let host = Client::new();
    let direct = Direct::new(&host);
    direct.stage(r#"{"stage":"preparing"}"#);
    let mut app = direct.page(&host, "4+2");
    let may = |app: &mut App, word: &str| line(app, &format!("computers-may {word}"));
    // It is the page's end.
    let to_the_end = |app: &mut App| {
        let r: Vec<i32> = line(app, "computers card").split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
        app.ask(&format!("wheel {} {} -400", r[0] + r[2] / 2, r[1] + r[3] * 3 / 4));
        app.still();
    };
    to_the_end(&mut app);
    // A phone sees no screen, and so there is nothing it could control.
    assert!(may(&mut app, "screens").contains(" off | See this Mac’s screens | Only a screen or window that you pick on the phone"));
    assert!(may(&mut app, "input").contains(" off dim | "));
    app.click("computers-may screens");
    until(|| direct.asked().contains(r#""screens":true"#));
    says(&mut app, "computers-may screens", " on | ");
    says(&mut app, "computers-may allow-screens", " | Allow…");
    assert!(!may(&mut app, "input").contains(" dim"));
    // macOS is asked once; after that it is a place in System Settings.
    app.click("computers-may allow-screens");
    until(|| direct.asked().contains(r#""do":"allow""#));
    says(&mut app, "computers-may allow-screens", " | System Settings…");
    // How a phone gets in here is folded away until it is wanted.
    assert!(!app.scene().contains("\ncomputers-may port "));
    app.click("computers-may details");
    see(&mut app, "\ncomputers-may port ");
    to_the_end(&mut app);
    app.click("computers-may port");
    app.ask("command 21");
    app.ask("commit 80");
    send_key(&mut app, RETURN, 0);
    says(&mut app, "computers-may port", "A number from 1024 to 65535.");
    app.ask("command 21");
    app.ask("commit 47800");
    send_key(&mut app, RETURN, 0);
    until(|| direct.asked().contains(r#""port":47800"#));
    // No phone at all: what one may do then says why nothing can be pressed.
    app.click("computers-may on");
    until(|| direct.asked().contains(r#""on":false"#));
    says(&mut app, "computers-shut", "turned off under Details");
    assert!(may(&mut app, "screens").contains(" on dim | "));
}
