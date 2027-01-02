//! A Keeper that ends at any moment, and whatever may begin the next one, by
//! chance: for what nobody thought of writing a test for (ADR-0061).
//!
//! A number makes of a computer all that happens there. It has three tabs, a
//! window and another computer beside it, and every second one a window of its
//! own too. In a round some ten things happen, with hardly a pause. The Keeper
//! is killed, shut down or hands over; a command begins one, as a phone that
//! comes back does; the folder it is found in is cleared, or its name there is
//! gone; the App is opened anew, or its look at the computers takes long; a
//! person presses what is offered, opens Search or Settings, goes to the other
//! computer or comes back. Then nothing happens any more, but that a person
//! answers what they are asked. Each tab has to be there once by then, in the
//! window as in the Core, without a word over it, and what is typed arrives.
//!
//! What it does not do: it fills no disk and damages no file, restarts no
//! computer and updates to no other version. No agent runs in its tabs, and no
//! chat and no file with edits is open. And the same number does the same
//! things, but never at quite the same moments: one that fell is to be run
//! often (`CHANCE_ONLY`).
//!
//! What it found, on 2 January 2027 (each has a test of its own by now, in
//! `keeper_ended`): a window stood there without its tabs, and nobody asked for
//! them. Once it took a Keeper that a command had begun for the one it had asked,
//! once it waited for its minute to be over while such a one ran, and once its
//! Keeper was killed as the App opened, before the first list. One is open still,
//! and falls here now and then: an App opens in the second in which the name of
//! its Keeper is gone, and that one ends before it has written it again. The
//! window says that it does not answer, until the App is opened once more.
use super::computers::THIS;
use super::keeper_ended::{keeper, names, tabs};
use super::*;
use std::path::Path;
use std::time::{Duration, Instant};

/// What a window offers a person to press once the Keeper ended.
const OFFERED: [&str; 4] = ["ended ok", "button begin", "button opening-again", "button tabs-again"];

/// Dice that fall the same way each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}

/// A computer with its windows, and what happened there so far.
struct Course<'a> {
    number: u64,
    pair: &'a Pair,
    /// The program of an earlier Moonship, whose commands begin a Keeper too.
    older: Option<&'a Path>,
    dice: Dice,
    app: Option<App>,
    /// The window of its own beside the main one.
    own: Option<u32>,
    began: Instant,
    helped: Instant,
    did: Vec<String>,
}

impl<'a> Course<'a> {
    fn new(number: u64, pair: &'a Pair, older: Option<&'a Path>) -> Self {
        for (folder, name) in [("Orbit", "One"), ("Orbit", "Two"), ("Atlas", "Three")] {
            terminal_in(&pair.here, folder, name);
        }
        terminal_in(&pair.there, "Comet", "There");
        pair.here.ok(&["focus", "2"]);
        let mut app = main_window(pair);
        see(&mut app, "\npane 2 ");
        until(|| app.row("studio.Comet").is_some());
        let own = number.is_multiple_of(2).then(|| own_window::open(&mut app, &own_window::project(&pair.here, "Atlas")));
        let dice = Dice(number.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        Course { number, pair, older, dice, app: Some(app), own, began: Instant::now(), helped: Instant::now(), did: Vec::new() }
    }

    fn app(&mut self) -> &mut App {
        self.app.as_mut().unwrap()
    }

    fn says(&mut self, what: impl std::fmt::Display) {
        self.did.push(format!("{:.2} {what}", self.began.elapsed().as_secs_f32()));
    }

    /// One thing happens, whatever came of the one before.
    fn happens(&mut self) {
        let here = &self.pair.here;
        // A window of its own is another one once the App is.
        match self.dice.below(if self.own.is_some() { 15 } else { 17 }) {
            0..=3 => {
                if let Some(pid) = kills(here) {
                    self.says(format!("kill {pid}"));
                }
            }
            what @ 4..=7 => {
                let command = ["shutdown", "layout", "layout", "handoff"][what as usize - 4];
                self.says(command);
                here.run(&[command]);
            }
            8 => {
                self.says("its look at the computers takes long");
                std::fs::write(held(self.pair), "").unwrap();
            }
            9 => {
                self.says("it is over");
                let _ = std::fs::remove_file(held(self.pair));
            }
            10 => drop(self.presses()),
            11 => {
                let opens = ["go-to-terminal", "command 1"][self.dice.below(2) as usize];
                self.says(opens);
                self.app().answer(opens);
            }
            12 => {
                let row = ["studio.Comet", "studio.Comet", "local.Orbit"][self.dice.below(3) as usize];
                self.says(format!("to {row}"));
                self.app().answer(&format!("go-to-row {row}"));
            }
            13 | 14 if self.older.is_some() => {
                self.says("layout of an earlier one");
                let _ = here.command_of(self.older.unwrap(), &["layout"]).output();
            }
            13 => {
                self.says("its name is gone");
                let _ = std::fs::remove_file(here.0.join("r/keeper.pid"));
            }
            14 => {
                self.says("its folder is cleared");
                for file in std::fs::read_dir(here.0.join("r")).into_iter().flatten().flatten() {
                    let _ = std::fs::remove_file(file.path());
                }
            }
            _ => {
                self.app = None;
                let pair = self.pair;
                // Every second time its Keeper is killed while it opens.
                let after = (self.dice.below(2) == 0).then(|| Duration::from_millis(self.dice.below(700)));
                self.says(format!("the App anew, kill after {after:?}"));
                self.app = std::thread::scope(|meanwhile| {
                    if let Some(after) = after {
                        meanwhile.spawn(move || {
                            std::thread::sleep(after);
                            kills(&pair.here)
                        });
                    }
                    Some(main_window(pair))
                });
            }
        }
    }

    /// A person presses the first that is offered, in whichever window. Whether
    /// anything was.
    fn presses(&mut self) -> bool {
        for window in [1].into_iter().chain(self.own) {
            let app = self.app();
            let pressed = OFFERED.into_iter().find(|what| own_window::within(app, window, |app| app.answer(&format!("click-on {what}"))).starts_with("ok"));
            if let Some(what) = pressed {
                self.says(format!("press {what}"));
                return true;
            }
        }
        false
    }

    /// What a person does who wants to go on at this computer.
    fn helps(&mut self) {
        let scene = self.app().scene();
        if scene.contains("\nsearch ") || scene.contains("\nsetting card ") {
            self.says("Esc");
            send_key(self.app(), 0x35, 0);
        } else if !self.presses() && !scene.contains("active-computer local ") && !scene.contains("\nopening ") {
            self.says("back");
            // One that was shut down has no row, and is chosen among the computers.
            if !self.app().answer("go-to-row local.Orbit").starts_with("ok") {
                self.app().answer("click-on button computers");
                self.app().answer(&format!("context-choose {THIS}"));
            }
        }
    }

    /// What is not as it was before anything happened.
    fn wrong(&mut self) -> Option<String> {
        let windows = [(1, &["One", "Two"][..])].into_iter().chain(self.own.map(|own| (own, &["Three"][..])));
        for (window, has) in windows {
            let scene = own_window::within(self.app(), window, App::scene);
            let over = ["ended card", "link", "opening", "search", "setting card"].into_iter().find(|what| scene.contains(&format!("\n{what} ")));
            if let Some(over) = over {
                return Some(format!("window {window} has its {over}"));
            }
            if names(&scene) != has || !scene.contains("active-computer local ") || !scene.contains("\npane ") {
                return Some(format!("window {window} shows {:?}", names(&scene)));
            }
        }
        running(&self.pair.here).is_none().then(|| "no Keeper runs".into())
    }

    /// Nothing happens any more, but what a person does who is asked: all is
    /// there again, and stays.
    fn rests(&mut self, round: u64) {
        let _ = std::fs::remove_file(held(self.pair));
        self.says("rest");
        let (since, mut well) = (Instant::now(), None::<Instant>);
        while well.is_none_or(|well| well.elapsed() < Duration::from_millis(1500)) {
            match self.wrong() {
                None => drop(well.get_or_insert_with(Instant::now)),
                Some(wrong) => {
                    assert!(since.elapsed() < Duration::from_secs(45), "computer {} in round {round}: {wrong}", self.number);
                    well = None;
                    // No person presses twice within a second.
                    if self.helped.elapsed() > Duration::from_secs(1) {
                        self.helps();
                        self.helped = Instant::now();
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(tabs(&self.pair.here), 3, "computer {} in round {round}", self.number);
        let (_, front) = pages::tabs(self.app());
        let words = format!("typed{round}");
        self.app().ask(&format!("commit {words}"));
        until_written(&self.pair.here, &front, &words);
        self.says(format!("well after {:.1?}", since.elapsed()));
    }
}

impl Drop for Course<'_> {
    fn drop(&mut self) {
        // How it came to that, of the one that fell.
        if std::thread::panicking() {
            eprintln!("--- computer {}: {}", self.number, self.did.join("; "));
        }
    }
}

/// The main window. It looks at the computers once there is no such file.
fn main_window(pair: &Pair) -> App {
    let mut command = pair.here.command(&["app", "--control"]);
    let mut app = App::launch(command.env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).env("MOONSHIP_TEST_COMPUTERS_GATE", held(pair)));
    app.ask("resize 1280 800");
    app
}

fn held(pair: &Pair) -> PathBuf {
    pair.here.lab().join("list.held")
}

/// The Keeper that runs there. Its file goes on to name one that was killed,
/// whose number may be another program's by now.
fn running(host: &Client) -> Option<String> {
    let pid = keeper(host)?;
    let named = Command::new("ps").args(["-o", "args=", "-p", &pid]).output().unwrap();
    String::from_utf8_lossy(&named.stdout).trim_end().ends_with("moonship keeper").then_some(pid)
}

/// Kills it, and tells which it was.
fn kills(host: &Client) -> Option<String> {
    let pid = running(host)?;
    let _ = Command::new("kill").args(["-KILL", &pid]).stderr(std::process::Stdio::null()).status();
    Some(pid)
}

/// `CHANCE_FIRST` is the number of the first computer, `CHANCE_MANY` how many of
/// them there are at once, and `CHANCE_ROUNDS` how many rounds each goes: 24
/// with 6 take a minute where 32 threads are. With `CHANCE_ONLY` all of them
/// have that one number. `CHANCE_OLDER` names the program of an earlier version,
/// whose commands begin Keepers of every fourth then too. One of before 0.62 loses
/// tabs by itself, where it is killed as it brings them back (ADR-0093).
#[test]
#[ignore = "by chance, run by hand: CHANCE_FIRST=1 CHANCE_MANY=24 CHANCE_ROUNDS=6 cargo test --test bridges -- --ignored keeper_by_chance --nocapture"]
fn a_keeper_that_ends_at_any_moment_leaves_each_tab_there_once() {
    let number = |name: &str| std::env::var(name).ok().map(|number| number.parse::<u64>().expect(name));
    let (first, many, rounds) = (number("CHANCE_FIRST").unwrap_or(1), number("CHANCE_MANY").unwrap_or(8), number("CHANCE_ROUNDS").unwrap_or(4));
    let (only, older) = (number("CHANCE_ONLY"), std::env::var_os("CHANCE_OLDER").map(PathBuf::from));
    let goes = |number: u64| {
        let pair = Pair::new();
        let mut course = Course::new(number, &pair, older.as_deref().filter(|_| number % 4 == 1));
        for round in 1..=rounds {
            for _ in 0..4 + course.dice.below(8) {
                course.happens();
                // Most of it comes at once, and some while the last is under way.
                let pause = [0, 30, 300, 1500, 2500][course.dice.below(5) as usize];
                std::thread::sleep(Duration::from_millis(course.dice.below(pause + 1)));
            }
            course.rests(round);
        }
        println!("computer {number} is well: {}", course.did.join("; "));
    };
    let fell: Vec<u64> = std::thread::scope(|all| {
        let computers: Vec<_> = (first..first + many).map(|number| only.unwrap_or(number)).map(|number| (number, all.spawn(move || goes(number)))).collect();
        computers.into_iter().filter_map(|(number, computer)| computer.join().is_err().then_some(number)).collect()
    });
    assert!(fell.is_empty(), "these fell: {fell:?}");
}
