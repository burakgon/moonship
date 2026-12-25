//! Pictures of the map of computers and phones, in the states a person can
//! find it in, dark, light and black, wide and narrow, each with what the
//! seam says of it beside it. The network is one that is only in memory.
//! Made by hand, to be looked at.
use super::wanted::Lab;
use super::*;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where they go, and which are asked for: all, or those whose name has one
/// of the words of `MAP_ONLY`.
struct Pictures {
    folder: PathBuf,
    only: Option<String>,
    network: PathBuf,
}

impl Pictures {
    fn new(here: &Client) -> Self {
        let folder = PathBuf::from(std::env::var_os("MAP_PICTURES").expect("MAP_PICTURES"));
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder, only: std::env::var("MAP_ONLY").ok(), network: here.0.join("network") }
    }

    fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|only| only.split(',').any(|word| name.contains(word)))
    }

    /// Has the network be another one, and waits until the map shows it.
    fn become_(&self, app: &mut App, word: &str) {
        std::fs::write(&self.network, word).unwrap();
        pause(1800);
        app.ask("mouse move 0 2 2");
    }

    fn take(&self, app: &mut App, name: &str, size: &str, themes: &[&str]) {
        if !self.wants(name) {
            return;
        }
        app.ask(&format!("resize {size}"));
        pause(400);
        for theme in themes {
            app.ask(&format!("appearance {}", if *theme == "light" { "light" } else { "dark" }));
            pause(350);
            app.ask(&format!("theme {theme}"));
            pause(500);
            let file = format!("{name}-{}-{theme}", size.split(' ').next().unwrap());
            app.ask(&format!("frame {}", self.folder.join(format!("{file}.png")).display()));
            std::fs::write(self.folder.join(format!("{file}.txt")), app.scene()).unwrap();
        }
    }
}

/// Lets what moves come to rest, `MAP_PATIENCE` times as long where much else
/// runs on the computer.
fn pause(milliseconds: u64) {
    let times = std::env::var("MAP_PATIENCE").ok().and_then(|times| times.parse().ok()).unwrap_or(1);
    std::thread::sleep(Duration::from_millis(milliseconds * times));
}

/// The middle of a device's tile in the window's pixels.
fn tile(app: &mut App, which: &str) -> (i32, i32) {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix(&format!("map-device {which} "))).unwrap_or_else(|| panic!("no {which}: {scene}"));
    let n: Vec<i32> = line.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    (n[0] + n[2] / 2, n[1] + n[3] / 2)
}

/// A point of a line, where a press finds it.
fn point(app: &mut App, which: &str) -> (i32, i32) {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix(&format!("{which} "))).unwrap_or_else(|| panic!("no {which}: {scene}"));
    let n: Vec<i32> = line.split(' ').take(2).map(|n| n.parse().unwrap()).collect();
    (n[0], n[1])
}

fn open(lab: &Lab, network: &Path) -> App {
    let mut app = App::launch(lab.command(&["app", "--control"]).env("MOONSHIP_TEST_NETWORK", network));
    until(|| app.scene().contains("\npane "));
    app.ask("resize 1280 860");
    app.ask("settings computers-and-phones");
    until(|| app.scene().contains("\nmap "));
    app
}

const BOTH: [&str; 2] = ["dark", "light"];

#[test]
#[ignore = "takes pictures: MAP_PICTURES=FOLDER cargo test --test bridges -- --ignored network_pictures"]
fn pictures_of_the_map() {
    // The computers of the rows are there: what the rows say of them and the
    // map's lines are the same.
    let lab = Lab::connected(&["studio", "mac-mini", "pc"]);
    let pictures = Pictures::new(&lab.here);
    std::fs::write(&pictures.network, "4+2").unwrap();
    let mut app = open(&lab, &pictures.network);
    let (wide, narrow, small) = ("1280 860", "760 860", "480 860");

    // At rest: one of each, four and two, many.
    for word in ["alone", "first-phone", "no-phone", "4+2", "half", "undecided", "9+3", "some", "many"] {
        let name = format!("rest-{}", word.replace('+', "-"));
        if !pictures.wants(&name) {
            continue;
        }
        pictures.become_(&mut app, word);
        pictures.take(&mut app, &name, wide, &BOTH);
        pictures.take(&mut app, &name, narrow, &BOTH);
    }
    pictures.become_(&mut app, "4+2");
    pictures.take(&mut app, "rest-4-2", "1736 1100", &["dark", "light", "oled"]);
    for word in ["4+2", "9+3", "first-phone"] {
        let name = format!("rest-{}", word.replace('+', "-"));
        if pictures.wants(&name) {
            pictures.become_(&mut app, word);
            pictures.take(&mut app, &name, small, &BOTH);
        }
    }

    // One away, one that somebody disconnected, one being connected: the
    // computer itself stands so too, and its row says it.
    for word in ["away", "off", "making", "asked", "older", "shut", "garbled", "unread"] {
        let name = format!("state-{word}");
        if !pictures.wants(&name) {
            continue;
        }
        let mut waits = None;
        match word {
            "away" => {
                lab.way("pc", "refused");
                lab.kill(Some("pc"));
            }
            "off" => lab.run(&["bridge", "disconnect", "mac-mini"]).unwrap(),
            "making" => {
                lab.run(&["bridge", "disconnect", "pc"]).unwrap();
                lab.way("pc", "slow");
                waits = Some(lab.command(&["bridge", "connect", "pc"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap());
            }
            _ => {}
        }
        pictures.become_(&mut app, word);
        pictures.take(&mut app, &name, wide, &BOTH);
        if ["shut", "garbled", "unread"].contains(&word) {
            pictures.take(&mut app, &name, small, &BOTH);
        }
        lab.way("pc", "open");
        if let Some(mut child) = waits {
            let _ = child.kill();
            let _ = child.wait();
        }
        for name in ["mac-mini", "pc"] {
            let _ = lab.run(&["bridge", "connect", name]);
        }
    }

    // The bar with a phone chosen, and with a computer chosen: where each
    // line is by itself, and where many share one.
    let phone = format!("phone:{:032x}", 0xa000);
    for (word, name, which) in [
        ("half", "chosen-phone", phone.as_str()),
        ("half", "chosen-computer", "computer:pc"),
        ("half", "chosen-here", "here"),
        ("some", "shared-phone", phone.as_str()),
        ("some", "shared-computer", "computer:pc"),
        ("some", "shared-here", "here"),
        ("many", "crowd-phone", phone.as_str()),
    ] {
        if !pictures.wants(name) {
            continue;
        }
        pictures.become_(&mut app, word);
        app.ask(&format!("resize {wide}"));
        pause(400);
        app.click(&format!("map-device {which}"));
        pause(500);
        app.ask("mouse move 0 2 2");
        pictures.take(&mut app, name, wide, &BOTH);
        pictures.take(&mut app, name, narrow, &["dark"]);
        app.ask("key down 35 0 1b 1b 1b");
    }
    // The line to one of many computers, and a phone whose name is written.
    app.ask(&format!("resize {wide}"));
    pictures.become_(&mut app, "9+3");
    let (x, y) = point(&mut app, "map-line here computer:pc");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {x} {y}"));
    pause(500);
    app.ask("mouse move 0 2 2");
    pictures.take(&mut app, "shared-line", wide, &BOTH);
    app.ask("key down 35 0 1b 1b 1b");
    pictures.become_(&mut app, "half");
    app.click(&format!("map-device {phone}"));
    until(|| app.scene().contains(" | Rename…\n"));
    let rename = app.scene().lines().filter_map(|line| line.strip_prefix("map-button ")).find(|line| line.ends_with(" | Rename…")).unwrap().split(' ').next().unwrap().to_owned();
    app.click(&format!("map-button {rename}"));
    until(|| app.scene().contains("\nmap-field "));
    pictures.take(&mut app, "naming", wide, &BOTH);
    pictures.take(&mut app, "naming", small, &BOTH);
    app.ask("key down 35 0 1b 1b 1b");
    app.ask("key down 35 0 1b 1b 1b");

    // A line drawn by hand: in the air, and over a tile that takes it.
    for size in [wide, small] {
        app.ask(&format!("resize {size}"));
        pause(400);
        let (from, to) = (tile(&mut app, &phone), tile(&mut app, "computer:pc"));
        app.ask(&format!("mouse down 0 {} {}", from.0, from.1));
        let half = ((from.0 + to.0) / 2, (from.1 + to.1) / 2);
        for (name, at) in [("drawing-air", half), ("drawing-taken", to)] {
            for step in 1..=6 {
                let along = |a: i32, b: i32| a + (b - a) * step / 6;
                app.ask(&format!("mouse drag 0 {} {}", along(from.0, at.0), along(from.1, at.1)));
            }
            pause(400);
            // The size stays: the line is in the hand.
            if pictures.wants(name) {
                for theme in BOTH {
                    app.ask(&format!("appearance {theme}"));
                    pause(350);
                    app.ask(&format!("theme {theme}"));
                    pause(300);
                    app.ask(&format!("frame {}", pictures.folder.join(format!("{name}-{}-{theme}.png", size.split(' ').next().unwrap())).display()));
                }
            }
        }
        // Back to where it came from: nothing is connected by that.
        app.ask(&format!("mouse drag 0 {} {}", from.0, from.1));
        app.ask(&format!("mouse up 0 {} {}", from.0, from.1));
    }
}

/// What an agent asks, as it comes while a person works: over a Terminal,
/// wide and narrow, over Settings, and with the keys on an answer.
#[test]
#[ignore = "takes pictures: MAP_PICTURES=FOLDER cargo test --test bridges -- --ignored network_pictures"]
fn pictures_of_an_agents_question() {
    let lab = Lab::connected(&["studio", "mac-mini", "pc"]);
    let pictures = Pictures::new(&lab.here);
    let (wide, narrow, small) = ("1280 860", "760 860", "480 860");
    let work = r"printf '\033[1m$\033[0m moonship network connect \047iPhone 17 Pro\047 studio mac-mini pc\nA person is asked now. Their answer makes the change.\n\n'; printf '%s\n' '   Compiling orbit v1.4.0' '    Finished `dev` profile in 41.20s' '     Running unittests src/main.rs' '' 'running 1582 tests' 'test result: ok. 1582 passed; 0 failed' ''; exec cat";
    lab.here.ok(&["open", "--", "sh", "-c", work]);
    for word in ["asked", "asked-all", "asked-less"] {
        let name = format!("ask-{word}");
        if !pictures.wants(&name) {
            continue;
        }
        std::fs::write(&pictures.network, word).unwrap();
        let mut app = App::launch(lab.command(&["app", "--control"]).env("MOONSHIP_TEST_NETWORK", &pictures.network));
        app.ask(&format!("resize {wide}"));
        until(|| app.scene().contains("\nnetwork-ask card "));
        app.ask("mouse move 0 2 2");
        pictures.take(&mut app, &name, wide, &["dark", "light", "oled"]);
        for size in [narrow, small, "1280 560"] {
            let name = if size == "1280 560" { format!("{name}-low") } else { name.clone() };
            pictures.take(&mut app, &name, size, &BOTH);
        }
        if word != "asked" {
            continue;
        }
        app.ask(&format!("resize {wide}"));
        pause(400);
        app.click("network-ask card");
        for _ in 0..2 {
            app.ask("key down 30 0 09 09 09");
        }
        app.ask("mouse move 0 2 2");
        pictures.take(&mut app, &format!("{name}-keys"), wide, &BOTH);
        app.ask("settings general");
        until(|| app.scene().contains("\nsetting card "));
        pictures.take(&mut app, &format!("{name}-settings"), wide, &BOTH);
        pictures.take(&mut app, &format!("{name}-settings"), small, &BOTH);
    }
}

/// The card that connects a phone in each of its steps, what a phone may do
/// here, and the question before one is removed.
#[test]
#[ignore = "takes pictures: MAP_PICTURES=FOLDER cargo test --test bridges -- --ignored network_pictures"]
fn pictures_of_the_card_the_switches_and_the_question() {
    let lab = Lab::connected(&["studio", "mac-mini", "pc"]);
    let (here, pictures) = (&lab.here, Pictures::new(&lab.here));
    let direct = here.0.join("direct");
    std::fs::create_dir_all(&direct).unwrap();
    let put = |name: &str, words: &str| {
        let beside = direct.join(format!("{name}.new"));
        std::fs::write(&beside, words).unwrap();
        std::fs::rename(&beside, direct.join(name)).unwrap();
        pause(700);
    };
    let settings = |on: bool, screens: bool, sees: bool| {
        put(
            "settings",
            &format!(
                r#"{{"on":{on},"elsewhere":false,"port":47761,"networks":[{{"address":"local","here":true,"interface":"","kind":"local","on":true}},{{"address":"tailscale","here":true,"interface":"","kind":"tailscale","on":false}},{{"address":"192.0.2.7","here":true,"interface":"en0","kind":"other","on":false}},{{"address":"192.0.2.9","here":false,"interface":"","kind":"other","on":true}}],"announce":true,"screens":{screens},"screens_allowed":"{}","input":false,"input_allowed":"unasked","links":true,"web":true,"tailscale_list":true}}"#,
                if sees { "yes" } else { "unasked" }
            ),
        )
    };
    let shows = format!(
        r#"{{"stage":"shows","code":"{}","until":4102444800,"over":"192.0.2.7","networks":[{{"address":"192.0.2.7","here":true,"interface":"en0","kind":"local","on":true}},{{"address":"198.51.100.5","here":true,"interface":"utun4","kind":"tailscale","on":true}}]}}"#,
        "moonship-pair:".to_owned() + &"5e7f".repeat(58)
    );
    settings(true, false, false);
    put("joining", r#"{"stage":"preparing"}"#);
    std::fs::write(&pictures.network, "4+1").unwrap();
    let start = |more: &[(&str, &Path)]| {
        let mut command = lab.command(&["app", "--control"]);
        command.env("MOONSHIP_TEST_NETWORK", &pictures.network);
        for (name, value) in more {
            command.env(name, value);
        }
        let mut app = App::launch(&mut command);
        until(|| app.scene().contains("\npane "));
        app.ask("resize 1280 860");
        app
    };
    let (wide, narrow) = ("1280 860", "480 860");
    let mut app = start(&[("MOONSHIP_TEST_DIRECT", &direct)]);

    app.ask("settings computers-and-phones");
    until(|| app.scene().contains("\nmap-device here "));
    pictures.become_(&mut app, "4+2");
    app.ask(&format!("resize {wide}"));
    let remove = format!("computers-held-remove phone:{:032x}", 0xa000);
    super::network_page::reach(&mut app, &remove);
    app.click(&remove);
    until(|| app.scene().contains("\nremove-phone card "));
    for size in [wide, narrow] {
        pictures.take(&mut app, "question-remove", size, &BOTH);
    }
    app.ask("key down 35 0 1b 1b 1b");

    // The page's end, and all of its details.
    let end = |app: &mut App, size: &str| {
        app.ask(&format!("resize {size}"));
        pause(500);
        let scene = app.scene();
        let card = scene.lines().find_map(|line| line.strip_prefix("computers card ")).unwrap();
        let n: Vec<i32> = card.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
        app.ask(&format!("wheel {} {} -400", n[0] + n[2] / 2, n[1] + n[3] * 3 / 4));
        pause(400);
    };
    let again = |app: &mut App| {
        // The page asks how things are as it opens.
        app.ask("settings general");
        app.ask("settings computers-and-phones");
        until(|| app.scene().contains("\ncomputers-may screens "));
    };
    for (name, on, screens, sees) in [("may-first", true, false, false), ("may-allow", true, true, false), ("may-all", true, true, true), ("may-off", false, true, true)] {
        settings(on, screens, sees);
        again(&mut app);
        for size in [wide, narrow] {
            end(&mut app, size);
            pictures.take(&mut app, name, size, &BOTH);
        }
    }
    settings(true, true, true);
    again(&mut app);
    end(&mut app, wide);
    app.click("computers-may details");
    for size in [wide, narrow] {
        end(&mut app, size);
        pictures.take(&mut app, "details", size, &BOTH);
    }

    // The card, step by step.
    app.ask(&format!("resize {wide}"));
    pause(400);
    let both = |app: &mut App, name: &str| {
        for size in [narrow, wide] {
            pictures.take(app, name, size, &BOTH);
        }
        pause(300);
    };
    app.click("computers-phone");
    both(&mut app, "card-making");
    put("joining", &shows);
    both(&mut app, "card-code");
    put("joining", r#"{"stage":"compares","digits":"482913","who":{"name":"iPhone 17 Pro","kind":"phone"}}"#);
    both(&mut app, "card-digits");
    app.click("computers-choose");
    both(&mut app, "card-choosing");
    app.click("computers-main");
    both(&mut app, "card-joining");
    put("joining", r#"{"stage":"expired"}"#);
    both(&mut app, "card-gone");
    app.ask("key down 35 0 1b 1b 1b");
    put("joining", r#"{"stage":"off"}"#);
    app.click("computers-phone");
    both(&mut app, "card-off");
    drop(app);

    // Where the phone signs in with the password.
    let mut app = start(&[("MOONSHIP_TEST_PHONE_CARD", Path::new("example"))]);
    app.ask("settings computers-and-phones");
    until(|| app.scene().contains("\nmap-device here "));
    app.click("computers-phone");
    until(|| app.scene().contains("\ncomputers-code "));
    for size in [narrow, wide] {
        pictures.take(&mut app, "card-password", size, &BOTH);
    }
}
