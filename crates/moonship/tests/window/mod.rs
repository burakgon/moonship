//! The window, whatever is wrong with what it is a window of: its Core, its
//! Keeper, the folder they meet in and what they answer (ADR-0094). Each time
//! it opens, or stays, says what is the matter and goes on trying. Once the
//! cause is gone it is as it was, without a press.
use super::*;
use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;

pub mod front;
mod lists;
mod pictures;
mod starts;
mod stays;

const SILENT: &str = "Moonship’s background program does not answer. Trying again…";
/// The same of one that came up before: it can be ended.
const HANGS: &str = "Moonship’s background program does not answer. Your programs run on";
const ENDS: &str = "Moonship’s background program keeps ending. Starting it again…";

/// Opens the App, which has its window in a few seconds whatever is wrong.
#[track_caller]
fn opens(command: &mut Command) -> AppWindow {
    let began = Instant::now();
    let mut app = AppWindow::attend(command);
    let view = described_text(&mut app);
    assert!(began.elapsed() < Duration::from_secs(10), "the window took {:?}:\n{view}", began.elapsed());
    app
}

fn app(ms: &Moonship) -> Command {
    ms.command(&["app", "--control"])
}

/// A tab in an open window.
fn shown(ms: &Moonship) -> (String, AppWindow) {
    let id = ms.open(&["cat"]);
    let mut app = AppWindow::open_app(ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    app.hears_of_all();
    (id, app)
}

/// What the card at the foot of the work says: nothing where there is none.
fn said(app: &mut AppWindow) -> String {
    let words = |line: &str| Some(line.strip_prefix("link ")?.splitn(5, ' ').nth(4)?.to_owned());
    described_text(app).lines().find_map(words).unwrap_or_default()
}

/// Waits until it says that.
#[track_caller]
fn says(app: &mut AppWindow, words: &str) {
    assert!(comes(|| said(app) == words), "it never said {words:?}:\n{}", described_text(app));
}

/// Waits until it says that nothing answers, by which of the two sentences.
#[track_caller]
fn says_none_answers(app: &mut AppWindow) {
    assert!(comes(|| [SILENT, HANGS].contains(&&*said(app))), "it never said so:\n{}", described_text(app));
}

/// How often a tab shows a word.
fn shows(ms: &Moonship, id: &str, word: &str) -> usize {
    String::from_utf8_lossy(&ms.run(&["read", id]).stdout).matches(word).count()
}

/// The cause is gone: nothing is said any more, the tab is there, and what is
/// typed arrives in it, once.
#[track_caller]
fn is_as_it_was(ms: &Moonship, app: &mut AppWindow, id: &str) {
    assert!(comes(|| said(app).is_empty() && app.describe().find("pane", id).is_some()), "it does not come right:\n{}", described_text(app));
    let before = shows(ms, id, "again");
    assert_eq!(app.ask("paste again"), "ok");
    assert!(comes(|| shows(ms, id, "again") == before + 1), "what is typed does not arrive:\n{}", described_text(app));
    assert_eq!(said(app), "");
}

const ESCAPE: &str = "key down 35 0 1b 1b 1b";

fn kill(pid: &str, signal: &str) {
    assert!(Command::new("kill").args([signal, pid.trim()]).status().unwrap().success());
}

fn keeper(ms: &Moonship) -> String {
    fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap()
}

/// A Keeper makes again within a second or two what was cleared of its place
/// (ADR-0092), and not while it is stopped: for as long as this is kept.
struct Stopped(String);

impl Stopped {
    fn keeper_of(ms: &Moonship) -> Stopped {
        let pid = keeper(ms);
        kill(&pid, "-STOP");
        Stopped(pid)
    }
}

impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = Command::new("kill").args(["-CONT", self.0.trim()]).status();
    }
}

fn mode(path: &std::path::Path, mode: u32) {
    fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
}

/// A Core that ends as it begins, as one would that cannot read a file, from
/// its next start on: until the one that there was is put back.
struct Broken {
    program: PathBuf,
    real: PathBuf,
}

impl Broken {
    fn new(ms: &Moonship) -> Broken {
        let (program, real) = (ms.dir.join("moonship"), ms.dir.join("real"));
        fs::rename(&program, &real).unwrap();
        let new = ms.dir.join("wrapper");
        write_program(&new, format!("#!/bin/sh\n[ \"$1\" = core ] && exit 1\nexec '{}' \"$@\"\n", real.display()).as_bytes());
        fs::rename(new, &program).unwrap();
        kill(&ms.core_pid(), "-9");
        Broken { program, real }
    }

    fn mended(self) {
        fs::rename(self.real, self.program).unwrap();
    }
}
