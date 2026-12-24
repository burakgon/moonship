//! Walks at random through the windows of two computers, for what nobody
//! thought of writing a test for.
use super::super::list::two_workspaces;
use super::super::pages::done;
use super::life::{unsaved, write_in_a_file};
use super::seen::workspace;
use super::*;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// A window: its number, its computer, whether it waits for that, whether it
/// is away from the screen, and the Terminals it shows.
type Window = (u32, String, bool, bool, Vec<String>);

fn all(app: &mut App) -> Vec<Window> {
    let read = |line: &String| {
        let (window, shows) = line.split_once(" shows").unwrap();
        let words: Vec<&str> = window.split(' ').collect();
        (words[1].parse().unwrap(), words[2].to_owned(), words.contains(&"awaits"), words.contains(&"away"), shows.split_whitespace().map(str::to_owned).collect())
    };
    windows(app).iter().map(read).collect()
}

/// Asks a window for what it may also refuse.
fn say(app: &mut App, window: u32, line: &str) -> String {
    let said = within(app, window, |app| app.answer(line)).replace("\\n", "\n");
    if line != "describe" {
        println!("window {window}: {line}: {}", said.lines().next().unwrap_or_default());
    }
    said
}

fn terminals(host: &Client) -> Vec<String> {
    host.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).flat_map(|line| line.split(' ')).filter(|id| id.parse::<u32>().is_ok()).map(str::to_owned).collect()
}

/// By when no window waits for a computer that is there, one is on the screen,
/// nothing shows twice, and each page that was not closed has a tab of its own
/// in one window.
fn settled(app: &mut App, online: bool, opened: &[String]) {
    // A page that closed is there until its Undo is over.
    let due = Instant::now() + Duration::from_secs(30);
    loop {
        let list = all(app);
        let (mut wrong, mut there) = (Vec::new(), Vec::new());
        for (at, (number, computer, awaits, _, shows)) in list.iter().enumerate() {
            wrong.extend((*awaits && (online || computer == "local")).then(|| format!("window {number} waits")));
            let twice = list[..at].iter().any(|other| other.1 == *computer && other.4.iter().any(|id| shows.contains(id)));
            wrong.extend(twice.then(|| format!("window {number} shows what another does")));
            for line in say(app, *number, "describe").lines().filter_map(|line| line.strip_prefix("page ")) {
                let words: Vec<&str> = line.split(' ').collect();
                there.extend([format!("tab {} of window {number}", words[0]), words[1].to_owned()]);
            }
        }
        wrong.extend(list.iter().all(|window| window.3).then(|| "no window is on the screen".to_owned()));
        wrong.extend(there.iter().enumerate().filter(|(at, one)| there[..*at].contains(one)).map(|(_, one)| format!("{one} is there twice")));
        // The main window tells of its pages while it shows this computer.
        if list[0].1 == "local" {
            let done = done(app).replace("\\n", "\n");
            let times = |page: &str| there.iter().filter(|other| *other == page).count() + done.lines().filter(|line| *line == format!("close {page}")).count().min(1);
            wrong.extend(opened.iter().filter(|page| times(page) != 1).map(|page| format!("page {page} is not in one window: {there:?}")));
        }
        if wrong.is_empty() {
            return;
        }
        assert!(Instant::now() < due, "{wrong:?} in {:?}", windows(app));
        sleep(Duration::from_millis(100));
    }
}

/// `MOONSHIP_WALK` says the whole walk, a number.
#[test]
#[ignore = "a walk at random, run by hand: MOONSHIP_WALK=7 cargo test --test bridges -- --ignored windows_walked"]
fn windows_walked_at_random_lose_nothing_and_none_waits() {
    let seed: u64 = std::env::var("MOONSHIP_WALK").map_or(1, |seed| seed.parse().unwrap());
    // One of so many.
    let mut next = seed;
    let mut one = |of: usize| {
        next = next.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (next >> 33) as usize % of
    };
    let pair = Pair::new();
    let hosts = [&pair.here, &pair.there];
    let shell = |host: &Client, folder: &str| assert!(host.command(&["open", "--tab", "--", "cat"]).current_dir(folder).output().unwrap().status.success());
    let places = hosts.map(|host| {
        two_workspaces(host);
        let [search, draw] = ["Search", "Draw"].map(|name| workspace(host, name));
        std::fs::write(format!("{}/notes.txt", search.1), "Original\n").unwrap();
        [&search, &draw].iter().for_each(|(_, folder)| shell(host, folder));
        terminal_in(host, "Atlas", "Shell");
        ([format!("workspace {}", search.0), format!("workspace {}", draw.0), project(host, "Orbit")], [search.1, draw.1])
    });
    let mut app = main_window(&pair.here, &terminals(&pair.here)[0]);
    app.ask("page on");
    until(|| app.row("studio.Search").is_some());
    for computer in ["studio", "local"] {
        app.back_to(&format!("{computer}.Search"));
        write_in_a_file(&mut app, &format!("words of {computer}"));
    }
    let hold = pair.here.0.join("held");
    let goes_on = || drop(std::fs::remove_file(&hold));
    let (mut online, mut typed, mut opened) = (true, Vec::new(), Vec::new());
    for step in 1..=60 {
        let list = all(&mut app);
        let (number, computer, awaits, away, _) = list[one(list.len())].clone();
        let at = usize::from(computer != "local");
        let mut ask = |line: &str| say(&mut app, number, line);
        match one(20) {
            0..=3 => {
                // The answer would wait behind what is held back.
                goes_on();
                ask(&format!("open-window {}", places[at].0[one(3)]));
            }
            // A window closes, gives back what it has, or calls the main one.
            4 | 5 if list.len() > 1 && !away => drop(ask(["command 347", "command 346", "command 348"][one(3)])),
            6..=9 => {
                let scene = ask("describe");
                let rows: Vec<&str> = scene.lines().filter_map(|line| line.strip_prefix("workspace ")?.split(' ').next()).collect();
                let _ = rows.get(one(9)).map(|row| ask(&format!("click-on workspace {row}")));
            }
            10 | 11 => {
                let command = [2, 3, 7, 19, 24, 40, 45, 46, 60, 345][one(10)];
                ask(&format!("command {command}"));
                // What comes in front then has the keys, in a moment.
                sleep(Duration::from_millis(if [7, 345].contains(&command) { 700 } else { 0 }));
                if command == 345 {
                    goes_on();
                    settled(&mut app, online, &opened);
                }
            }
            12 => drop(terminals(hosts[at]).get(one(9)).map(|there| hosts[at].command(&["focus", there]).output())),
            13 => shell(hosts[at], &places[at].1[one(2)]),
            14 => {
                online = !online;
                println!("studio is there: {online}");
                pair.run(&["bridge", if online { "connect" } else { "disconnect" }, "studio"]);
                until(|| !online || !say(&mut app, 1, "describe").contains("\ncomputer studio ") || app.scene().lines().any(|line| line.starts_with("computer studio ") && line.contains(" online")));
                sleep(Duration::from_secs(1));
            }
            15 if hold.exists() => goes_on(),
            15 => {
                std::fs::write(&hold, "").unwrap();
                say(&mut app, 1, &format!("hold-back {} {}", ["give", "part"][one(2)], hold.display()));
            }
            // One for the main window waits while that shows another computer.
            16 if list[0].1 == "local" => {
                let agents = terminals(&pair.here);
                let page = say(&mut app, 1, &format!("page agent {} http://localhost:{}/", agents[one(agents.len())], 4000 + step));
                opened.push(page.trim_start_matches("ok").trim().to_owned());
            }
            16 | 17 => keys_to(&mut app, Some(number)),
            _ => {
                // What is typed on the way to a computer that is away waits.
                let scene = ask("describe");
                let rests = !awaits && !away && (online || at == 0 && number != 1) && !["\nlink ", " card ", " is not connected", "Reconnecting"].iter().any(|word| scene.contains(word));
                if let Some(terminal) = scene.lines().find_map(|line| line.strip_prefix("pane-keys ")?.split(' ').next()).filter(|_| rests) {
                    let word = format!("w{seed}x{step}y");
                    ask(&format!("commit {word}"));
                    typed.push(((at, terminal.to_owned()), word));
                }
            }
        }
        // What asks is told yes, or no.
        for (window, ..) in all(&mut app) {
            if say(&mut app, window, "describe").lines().any(|line| line.contains(" card ") && !line.starts_with("card ")) {
                say(&mut app, window, ["click-on close confirm", "key down 35 0 1b 1b 1b"][one(2)]);
            }
        }
        sleep(Duration::from_millis([0, 5, 30, 150][one(4)]));
        if step % 12 == 0 {
            goes_on();
            settled(&mut app, online, &opened);
        }
    }

    if !online {
        pair.run(&["bridge", "connect", "studio"]);
    }
    settled(&mut app, true, &opened);
    // The others close, and the main window has what they had.
    say(&mut app, 1, "reopen");
    numbers(&mut app)[1..].iter().for_each(|own| drop(say(&mut app, *own, "quit")));
    until(|| numbers(&mut app) == [1]);
    settled(&mut app, true, &opened);
    sleep(Duration::from_secs(1));
    for computer in ["studio", "local"] {
        app.back_to(&format!("{computer}.Search"));
        app.show_files("file notes.txt");
        app.click("explorer-file notes.txt");
        until(|| unsaved(&mut app));
    }
    // Each word is in the Terminal it was typed in, and in no other.
    let ids = (0..2).flat_map(|at| terminals(hosts[at]).into_iter().map(move |id| (at, id)));
    let texts: Vec<_> = ids.map(|(at, id)| (hosts[at].ok(&["read", &id]).replace('\n', ""), (at, id))).collect();
    for (id, word) in typed {
        let there: Vec<_> = texts.iter().filter(|(text, _)| text.contains(&word)).map(|(_, id)| id).collect();
        assert_eq!(there, texts.iter().map(|(_, other)| other).filter(|other| **other == id).collect::<Vec<_>>(), "{word}");
    }
}
