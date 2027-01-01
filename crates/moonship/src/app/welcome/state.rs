//! What the Welcome page keeps of itself: whether it was closed, and the
//! steps a person finished on it by a choice. One small file beside the
//! window's restore file, written whole; a line it does not read stays in it
//! and is no reason to show the page again, nor is a file that cannot be read.
use crate::app::kept;
use std::path::{Path, PathBuf};

/// The steps, in their order on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Step {
    Agents,
    OpenAs,
    Look,
    Alerts,
    Command,
    Project,
    Devices,
}

pub const STEPS: [Step; 7] = [Step::Agents, Step::OpenAs, Step::Look, Step::Alerts, Step::Command, Step::Project, Step::Devices];

impl Step {
    /// Its word in the file and on the seam.
    pub fn word(self) -> &'static str {
        match self {
            Step::Agents => "agents",
            Step::OpenAs => "open-as",
            Step::Look => "look",
            Step::Alerts => "alerts",
            Step::Command => "command",
            Step::Project => "project",
            Step::Devices => "devices",
        }
    }

    pub fn named(word: &str) -> Option<Step> {
        STEPS.into_iter().find(|step| step.word() == word)
    }

    /// Its place among the steps, from 0.
    pub fn at(self) -> usize {
        STEPS.iter().position(|step| *step == self).unwrap_or(0)
    }
}

/// Whether the page was ever shown, and closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    /// Never shown here: no file.
    #[default]
    Never,
    /// Shown at a first start and not closed yet: the next start shows it
    /// again, so that quitting at once does not lose it.
    Open,
    Closed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub shown: Shown,
    /// The steps finished on the page by a choice: those whose being done
    /// cannot be read from the computer, as the look chosen.
    pub chose: Vec<Step>,
}

impl State {
    /// What a file says: a line `shown = open|closed`, a line `chose = WORD…`.
    pub fn parse(text: &str) -> State {
        let mut state = State::default();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default();
            let Some((name, value)) = line.split_once('=') else { continue };
            match (name.trim(), value.trim()) {
                ("shown", "open") => state.shown = Shown::Open,
                ("shown", "closed") => state.shown = Shown::Closed,
                ("chose", words) => {
                    state.chose = words.split_whitespace().filter_map(Step::named).collect();
                    state.chose.sort_unstable();
                    state.chose.dedup();
                }
                _ => {}
            }
        }
        state
    }

    /// The words of its two lines.
    fn says(&self) -> (&'static str, String) {
        let shown = match self.shown {
            Shown::Never => "never",
            Shown::Open => "open",
            Shown::Closed => "closed",
        };
        (shown, self.chose.iter().map(|step| step.word()).collect::<Vec<_>>().join(" "))
    }

    pub fn choose(&mut self, step: Step) -> bool {
        if self.chose.contains(&step) {
            return false;
        }
        self.chose.push(step);
        self.chose.sort_unstable();
        true
    }
}

/// The file: beside the window's restore file.
pub fn path() -> Option<PathBuf> {
    kept::place("welcome")
}

/// An error where there is one that cannot be read.
pub fn read(path: &Path) -> Result<State, String> {
    Ok(State::parse(&String::from_utf8_lossy(&kept::read(path)?.unwrap_or_default())))
}

/// Writes it whole: a new file renamed over the old one.
pub fn write(path: &Path, state: &State) -> Result<(), String> {
    let (shown, chose) = state.says();
    kept::set(path, "# What Moonship's Welcome page keeps of itself.", &[("shown", shown), ("chose", &chose)])
}

/// What a start finds of earlier ones, beside the page's own file.
#[derive(Clone, Copy, Debug, Default)]
pub struct Before {
    /// The notes of a version were read, or a first version was noted.
    pub release_read: bool,
    /// Terminals or projects of an earlier start wait to be restored.
    pub restore: bool,
    /// A settings file was written.
    pub settings: bool,
}

/// Whether this start shows the page by itself: a person's first start,
/// or one after a first start that did not close it. Someone who updates
/// from an earlier version left notes read, Terminals, projects or
/// settings: they never get it as a first start. A window driven by a test
/// or showing another computer never shows it by itself.
pub fn shows_at_start(shown: Shown, before: Before, control: bool, remote: bool) -> bool {
    if control || remote {
        return false;
    }
    match shown {
        Shown::Closed => false,
        Shown::Open => true,
        Shown::Never => !before.release_read && !before.restore && !before.settings,
    }
}

/// The same, read from this computer, before the window or its Core
/// leaves the first files of a new person; and the file noted as shown
/// where it shows.
pub fn at_start(control: bool, remote: bool) -> bool {
    let (Some(path), Some(restore)) = (path(), crate::restore::path()) else { return false };
    let Ok(mut state) = read(&path) else { return false };
    // What cannot be looked at now is not for that a new person's.
    let there = |path: &Path| !path.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    let before = Before {
        release_read: there(&restore.with_file_name("release-read")),
        restore: there(&restore) || there(&restore.with_file_name("restore.projects")),
        settings: crate::settings::path().is_some_and(|settings| there(&settings)),
    };
    let shows = shows_at_start(state.shown, before, control, remote);
    if shows && state.shown == Shown::Never {
        state.shown = Shown::Open;
        let _ = write(&path, &state);
    }
    shows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_first_start_or_one_after_a_first_that_was_not_closed_shows_the_page() {
        let new = Before::default();
        assert!(shows_at_start(Shown::Never, new, false, false));
        assert!(shows_at_start(Shown::Open, Before { release_read: true, ..new }, false, false));
        assert!(!shows_at_start(Shown::Closed, new, false, false));
        // Someone who updates: notes read, Terminals or projects, settings.
        for before in [Before { release_read: true, ..new }, Before { restore: true, ..new }, Before { settings: true, ..new }] {
            assert!(!shows_at_start(Shown::Never, before, false, false), "{before:?}");
        }
        // A test's window and another computer's never.
        assert!(!shows_at_start(Shown::Never, new, true, false));
        assert!(!shows_at_start(Shown::Open, new, false, true));
    }

    #[test]
    fn the_page_is_open_or_closed_wherever_the_writing_of_that_ends() {
        let closed = State { shown: Shown::Closed, chose: vec![Step::Look] };
        kept::before_or_after(|| path().unwrap(), "shown = open\nalso = later\n", "shown = closed\nalso = later\nchose = look\n", || {
            let _ = write(&path().unwrap(), &closed);
        });
    }

    #[test]
    fn a_file_reads_back_as_written_and_a_line_that_it_does_not_know_stays() {
        let state = State { shown: Shown::Closed, chose: vec![Step::OpenAs, Step::Look] };
        let path = std::env::temp_dir().join(format!("ms-welcome-{}", std::process::id()));
        write(&path, &state).unwrap();
        assert_eq!(read(&path), Ok(state.clone()));
        // A line of a later version stays, and the words of this one beside it.
        std::fs::write(&path, "shown = open\nalso = later\n").unwrap();
        write(&path, &state).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "shown = closed\nalso = later\nchose = open-as look\n");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(read(&path).is_err() && write(&path, &state).is_err() && path.is_dir());
        std::fs::remove_dir(&path).unwrap();
        assert_eq!(read(&path), Ok(State::default()));
        let _ = std::fs::remove_file(path.with_file_name(format!("ms-welcome-{}.lock", std::process::id())));
        let odd = "shown = closed\nchose = look bogus look agents\nshown\n= open\n\u{0}\nchose";
        assert_eq!(State::parse(odd), State { shown: Shown::Closed, chose: vec![Step::Agents, Step::Look] });
        assert_eq!(State::parse(""), State::default());
    }
}
