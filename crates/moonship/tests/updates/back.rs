//! An update that does not come up on this computer gives its place back: with
//! the real App, in a folder that stands for where a person has it.
use super::*;
use std::path::{Path, PathBuf};

const NEXT: &str = "99.0.0";
/// How long this lab's Moonship waits for a version to come up, in
/// milliseconds, in place of a minute. A Mac looks through each program it does
/// not know before that runs, one after the other, and here many come at once.
const MINUTE: &str = if cfg!(target_os = "macos") { "20000" } else { "4000" };
/// The same where its window says first what is the matter, which it does not
/// in the first seconds: a minute as it is, as nobody waits for its end.
const LONGER: &str = "60000";

/// The App of a person, whose version before is set aside beside it as an
/// update leaves it. What opens it is the test's own program.
struct Home {
    ms: Moonship,
    place: PathBuf,
    aside: PathBuf,
    minute: &'static str,
    /// Where the App looks for its Core, if that is another folder than its own.
    run: Option<PathBuf>,
}

const PROGRAM: &str = if cfg!(target_os = "macos") { "Contents/MacOS/moonship" } else { "bin/moonship" };

/// Makes an App at `at`, of this version.
fn app(at: &Path, n: usize) {
    std::fs::create_dir_all(at.join(PROGRAM).parent().unwrap()).unwrap();
    program::place(&at.join(PROGRAM), n);
    std::fs::write(at.join("VERSION"), version!()).unwrap();
}

/// The same that is another version: it says so, and does what `opens` says as
/// it is opened.
fn another(at: &Path, version: &str, opens: &str) {
    std::fs::create_dir_all(at.join(PROGRAM).parent().unwrap()).unwrap();
    write_program(&at.join(PROGRAM), format!("#!/bin/sh\ncase \"$1\" in\n  --version) echo 'Moonship {version}' ;;\n  app) {opens} ;;\nesac\n").as_bytes());
    std::fs::write(at.join("VERSION"), version).unwrap();
}

impl Home {
    /// With `version` in the place, and `before` set aside for it.
    fn new(version: &str, before: &str) -> Home {
        let ms = Moonship::new();
        let folder = ms.dir.canonicalize().unwrap().join("programs");
        let (name, aside) = if cfg!(target_os = "macos") { ("Moonship.app", format!("Moonship {before} (before the update).bundle")) } else { ("moonship", format!("moonship-{before}")) };
        let home = Home { ms, place: folder.join(name), aside: folder.join(aside), minute: MINUTE, run: None };
        home.notes(version, before);
        home
    }

    fn notes(&self, version: &str, before: &str) {
        let text = format!(r#"{{"places":[{{"place":"{}","version":"{version}","before":"{before}","aside":"{}"}}]}}"#, self.place.display(), self.aside.display());
        std::fs::create_dir_all(self.ms.dir.join("state")).unwrap();
        std::fs::write(self.ms.dir.join("state/exchanged"), text).unwrap();
    }

    fn noted(&self) -> String {
        std::fs::read_to_string(self.ms.dir.join("state/exchanged")).unwrap_or_default()
    }

    fn fell(&self) -> String {
        std::fs::read_to_string(self.ms.dir.join("state/fell")).unwrap_or_default()
    }

    fn command(&self, tree: &Path, args: &[&str]) -> Command {
        let mut command = self.ms.command_from(&tree.join(PROGRAM), args);
        command.env("MOONSHIP_TEST_MINUTE", self.minute).env("MOONSHIP_TEST_OPEN", self.ms.dir.join("opens"));
        command.envs(self.run.iter().map(|run| ("MOONSHIP_RUNTIME_DIR", run)));
        command
    }

    /// What the system opens the App with: `does`, with the App as `$1`. Each
    /// time is noted with the version that is there.
    fn opens(&self, does: &str) {
        let noted = self.ms.dir.join("opened");
        write_program(&self.ms.dir.join("opens"), format!("#!/bin/sh\n\"$1/{PROGRAM}\" --version >> '{}'\n{does}\n", noted.display()).as_bytes());
    }

    /// The App, in a window that is driven by nobody, and quits once the test is
    /// through or its folder is gone.
    fn opens_a_window(&self) {
        let here = self.ms.dir.display();
        self.opens(&format!("mkfifo '{here}/driven'; (while [ -d '{here}/home' ] && [ ! -e '{here}/through' ]; do sleep 0.1; done) > '{here}/driven' 2> /dev/null &\necho $$ > '{here}/window'; exec \"$1/{PROGRAM}\" app --control < '{here}/driven' > /dev/null 2>&1"));
    }

    fn window_quits(&self) {
        std::fs::write(self.ms.dir.join("through"), "").unwrap();
        let (window, deadline) = (std::fs::read_to_string(self.ms.dir.join("window")).unwrap(), patience());
        while still_running(window.trim()) {
            assert!(Instant::now() < deadline, "its window does not quit");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn opened(&self) -> Vec<String> {
        std::fs::read_to_string(self.ms.dir.join("opened")).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    /// The App that was replaced has the new one opened, once it is gone
    /// itself: whether that went well, and what it said.
    fn replaced_opens_the_new_one(&self) -> (bool, String) {
        let mut gone = Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        let out = self.command(&self.aside, &["relaunch", &gone.id().to_string(), self.place.to_str().unwrap()]).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    fn stands(&self) -> String {
        let out = self.command(&self.place, &["--version"]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }
}

fn this() -> String {
    format!("Moonship {}", version!())
}

#[test]
fn a_new_version_that_ends_or_hangs_as_it_opens_gives_its_place_back_to_the_one_before() {
    for (opens, why) in [("exit 42", "it ended"), ("exec sleep 60", "it hung")] {
        let home = Home::new(NEXT, version!());
        app(&home.aside, 0);
        another(&home.place, NEXT, opens);
        home.opens(&format!("exec \"$1/{PROGRAM}\" app --control"));
        let (went, said) = home.replaced_opens_the_new_one();
        assert!(went && said.contains(&format!("99.0.0 did not come up: {why}")), "{said}");
        // The one before is in its place, and was opened from there.
        assert_eq!((home.stands(), home.opened()), (this(), vec!["Moonship 99.0.0".into(), this()]), "{said}");
        assert!(!home.aside.exists());
        // It does not come by itself again, and the person reads why.
        assert_eq!(home.fell(), "99.0.0\n");
        let deadline = patience();
        while !home.noted().is_empty() {
            assert!(Instant::now() < deadline, "the one before never took it in: {}", home.noted());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn the_app_says_that_a_version_gave_its_place_back_to_it() {
    let home = Home::new(NEXT, version!());
    app(&home.place, 0);
    let noted = home.noted().replace(r#""aside""#, r#""stage":"fell","aside""#);
    std::fs::write(home.ms.dir.join("state/exchanged"), noted).unwrap();
    let mut window = AppWindow::attend(&mut home.command(&home.place, &["app", "--control"]));
    let says = format!("Moonship 99.0.0 could not start on this computer, so this is {} again.", this());
    let deadline = patience();
    while !window.ask("describe").contains(&says) {
        assert!(Instant::now() < deadline, "it never says so: {}", window.ask("describe"));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(home.noted(), "");
    // Said once.
    drop(window);
    let mut window = AppWindow::attend(&mut home.command(&home.place, &["app", "--control"]));
    assert!(!window.ask("describe").contains("could not start on this computer"));
}

#[test]
fn a_version_that_comes_up_keeps_its_place_and_the_one_before_goes_once_its_core_has_served() {
    let home = Home::new(version!(), "0.1.0");
    app(&home.place, 0);
    // The one before, which could open it: the program under test by another
    // name, as it is its own helper here.
    app(&home.aside, 1);
    home.opens_a_window();
    let (went, said) = home.replaced_opens_the_new_one();
    assert!(went && !said.contains("did not come up"), "{said}");
    assert_eq!((home.stands(), home.opened(), home.fell()), (this(), vec![this()], String::new()), "{said}");
    assert!(home.noted().contains(r#""stage":"up""#), "{}", home.noted());
    let deadline = patience();
    while home.aside.exists() || !home.noted().is_empty() {
        assert!(Instant::now() < deadline, "what was set aside stays: {}", home.noted());
        std::thread::sleep(Duration::from_millis(50));
    }
    home.window_quits();
}

/// Its window stands and says why there is no Core (ADR-0094). The version
/// before could begin none either.
#[test]
fn a_version_keeps_its_place_where_its_folder_cannot_be_used() {
    use std::os::unix::fs::PermissionsExt;
    let mut home = Home::new(version!(), "0.1.0");
    home.minute = LONGER;
    app(&home.place, 0);
    app(&home.aside, 1);
    let run = home.ms.dir.join("run");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o777)).unwrap();
    home.opens_a_window();
    let (went, said) = home.replaced_opens_the_new_one();
    assert!(went && !said.contains("did not come up"), "{said}");
    assert_eq!((home.stands(), home.opened(), home.fell()), (this(), vec![this()], String::new()), "{said}");
    // Nobody knows yet whether it comes up.
    assert!(home.aside.exists() && home.noted().contains(r#""stage":"left""#), "{}", home.noted());
    home.window_quits();
}

/// The list waits for them, and its Core answers what is asked beside them.
#[test]
fn a_version_keeps_its_place_while_its_tabs_are_long_in_coming() {
    use crate::window::front::{Front, Rule, restore};
    let mut home = Home::new(version!(), "0.1.0");
    home.minute = LONGER;
    app(&home.place, 0);
    app(&home.aside, 1);
    home.ms.open(&["cat"]);
    let front = Front::new(&home.ms, Rule::Holds(restore));
    home.run = Some(front.run.clone());
    home.opens_a_window();
    let (went, said) = home.replaced_opens_the_new_one();
    assert!(went && !said.contains("did not come up"), "{said}");
    assert_eq!((home.stands(), home.opened(), home.fell()), (this(), vec![this()], String::new()), "{said}");
    assert!(home.noted().contains(r#""stage":"up""#), "{}", home.noted());
    front.is(Rule::Passes);
    home.window_quits();
}

#[test]
fn the_third_start_by_hand_that_ends_at_once_puts_the_version_before_back() {
    let home = Home::new(version!(), "0.1.0");
    app(&home.place, 0);
    another(&home.aside, "0.1.0", "true");
    home.opens("true");
    let start = || {
        let out = home.command(&home.place, &["app", "--control"]).stdin(Stdio::null()).env("MOONSHIP_CRASH", "app").output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    for n in [1, 2] {
        let (went, said) = start();
        assert!(!went && home.noted().contains(&format!(r#""starts":{n}"#)), "{}: {said}", home.noted());
        assert_eq!(home.stands(), this());
    }
    let (_, said) = start();
    assert_eq!(home.stands(), "Moonship 0.1.0", "{said}");
    assert!(!home.aside.exists() && home.noted().contains(r#""stage":"fell""#), "{}", home.noted());
    assert_eq!(home.fell(), format!("{}\n", version!()));
}

/// Its window stands whatever is wrong behind it (ADR-0094), here a Keeper that
/// cannot begin. So that App does not end by itself: its person reads for a
/// while that nothing answers, and quits it. One that quits it at once cannot
/// tell.
#[test]
fn a_start_counts_where_its_person_quits_it_as_nothing_answers() {
    let home = Home::new(version!(), "0.1.0");
    app(&home.place, 0);
    another(&home.aside, "0.1.0", "true");
    for (waits, stage) in [(false, "left"), (true, "begun")] {
        let mut window = AppWindow::attend(home.command(&home.place, &["app", "--control"]).env("MOONSHIP_CRASH", "keeper"));
        window.describe_until(|d| !waits || d.find("button", "copy-details").is_some());
        assert_eq!(window.ask("quit"), "");
        assert!(home.noted().contains(&format!(r#""stage":"{stage}""#)), "{stage}: {}", home.noted());
    }
}

/// The updater was ended right after its one step, as where the power goes, so
/// no Core was asked to go on and noted for the Keeper where it stands. That
/// goes by the note of the update.
#[test]
fn a_version_of_which_no_core_begins_gives_its_place_back_also_where_its_update_was_cut_off() {
    let home = Home::new(NEXT, version!());
    app(&home.place, 0);
    let run = |args: &[&str]| String::from_utf8(home.command(&home.place, args).output().unwrap().stdout).unwrap().trim().to_owned();
    let id = run(&["open", "--", "sh", "-c", "echo $$ > \"$HOME/job\"; echo before; exec sleep 600"]);
    home.ms.wait_for_screen(&id, |rows| rows.contains(&"before"));
    std::fs::rename(&home.place, &home.aside).unwrap();
    another(&home.place, NEXT, "true");
    home.notes(NEXT, version!());
    assert!(!home.ms.dir.join("state/before").exists());
    assert!(Command::new("kill").args(["-9", home.ms.core_pid().trim()]).status().unwrap().success());
    let deadline = patience();
    while home.stands() != this() || run(&["layout"]) != format!("tab {id}") {
        assert!(Instant::now() < deadline, "no Core begins: {}", std::fs::read_to_string(home.ms.dir.join("run/core.log")).unwrap_or_default());
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!home.aside.exists() && home.fell() == "99.0.0\n", "{}", home.noted());
    assert!(still_running(std::fs::read_to_string(home.ms.dir.join("home/job")).unwrap().trim()));
}

/// The Keeper begins the Core of the version before from where it was set
/// aside, as no Core of the new one comes up.
#[test]
fn a_core_that_is_begun_from_where_it_was_set_aside_takes_its_place_again() {
    let home = Home::new(NEXT, version!());
    app(&home.aside, 0);
    another(&home.place, NEXT, "true");
    // Without a Keeper it ends by itself, after it went to its place.
    let out = home.command(&home.aside, &["core"]).stdin(Stdio::null()).output().unwrap();
    assert_eq!((home.stands(), home.fell().as_str()), (this(), "99.0.0\n"), "{out:?}");
    assert!(!home.aside.exists() && home.noted().contains(r#""stage":"fell""#), "{}", home.noted());
}

/// As over SSH, or on a computer without a screen, or in a shell that is told of
/// one that is gone: no version opens a window there.
#[cfg(target_os = "linux")]
#[test]
fn a_start_where_no_window_can_be_opened_says_nothing_against_the_version() {
    for screen in ["", ":77"] {
        let home = Home::new(version!(), "0.1.0");
        app(&home.place, 0);
        another(&home.aside, "0.1.0", "true");
        home.opens("true");
        for n in 1..=4 {
            let mut start = home.command(&home.place, &["app"]);
            let out = start.env("DISPLAY", screen).env_remove("WAYLAND_DISPLAY").env("XDG_RUNTIME_DIR", home.ms.dir.join("home")).stdin(Stdio::null()).output().unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success() && said.contains("cannot open Wayland or X11 display"), "{said}");
            assert_eq!((home.stands(), home.fell()), (this(), String::new()), "after {n} of them on {screen:?}: {said}");
        }
    }
}

/// What opens an App can refuse for a moment, as where the computer is short of
/// processes or the service that does it is begun anew.
#[test]
fn an_app_that_is_not_opened_at_the_first_word_is_asked_for_once_more() {
    let home = Home::new(version!(), "0.1.0");
    app(&home.place, 0);
    app(&home.aside, 1);
    home.opens_a_window();
    let (opens, away) = (home.ms.dir.join("opens"), home.ms.dir.join("opens-soon"));
    std::fs::rename(&opens, &away).unwrap();
    let soon = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        std::fs::rename(away, opens).unwrap();
    });
    let (went, said) = home.replaced_opens_the_new_one();
    soon.join().unwrap();
    assert!(went && !said.contains("did not come up"), "{said}");
    assert_eq!((home.stands(), home.opened(), home.fell()), (this(), vec![this()], String::new()), "{said}");
    home.window_quits();
}

/// Nothing could be written as it began, and a moment later it could: here the
/// folder was shut, which the Core opens again, and elsewhere the disk was full.
/// An earlier start of it may be noted there, of which nothing runs.
#[test]
fn a_version_that_could_not_note_its_start_at_first_keeps_its_place() {
    use std::os::unix::fs::PermissionsExt;
    for earlier in ["", r#""stage":"begun","starts":1,"process":1,"since":1,"#] {
        let home = Home::new(version!(), "0.1.0");
        app(&home.place, 0);
        app(&home.aside, 1);
        home.opens_a_window();
        std::fs::write(home.ms.dir.join("state/exchanged"), home.noted().replace(r#""aside""#, &format!(r#"{earlier}"aside""#))).unwrap();
        std::fs::set_permissions(home.ms.dir.join("state"), std::fs::Permissions::from_mode(0o500)).unwrap();
        let (went, said) = home.replaced_opens_the_new_one();
        assert!(went && !said.contains("did not come up"), "{said}");
        assert_eq!((home.stands(), home.opened(), home.fell()), (this(), vec![this()], String::new()), "{said}");
        assert!(home.noted().contains(r#""stage":"up""#), "{}", home.noted());
        home.window_quits();
    }
}
