//! Whether an update asks something. No updater tells that it does, so it
//! is told from three things together, each of which cries wolf alone: how
//! its program set its terminal, how long nothing was printed, and what the
//! line under the cursor looks like.
//!
//! What it cannot see: a question put elsewhere, as in a browser or in a
//! window of the system's, and one that neither looks like a question nor
//! takes the terminal. Those are quiet, which is said after two minutes
//! (`QUIET`), and what was printed can be read at any time.

use std::time::Duration;

/// How a program set the terminal it reads: what `stty` calls echo and
/// icanon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// As a shell leaves it for a command: lines, shown as they are typed.
    #[default]
    Lines,
    /// Lines that are not shown: a password, and nothing else, is read so.
    Hidden,
    /// Each key as it is pressed: a menu, or a spinner that hides typing.
    Keys,
}

impl Mode {
    pub fn word(self) -> &'static str {
        match self {
            Mode::Lines => "lines",
            Mode::Hidden => "hidden",
            Mode::Keys => "keys",
        }
    }

    pub fn of(word: &str) -> Mode {
        [Mode::Hidden, Mode::Keys].into_iter().find(|mode| mode.word() == word).unwrap_or_default()
    }
}

/// How long after the last output a program that reads hidden lines asks:
/// as soon as it is seen.
const HIDDEN: Duration = Duration::from_millis(900);
/// One whose line is a question, as `Proceed? [Y/n]`.
const ASKED: Duration = Duration::from_secs(3);
/// One that takes each key: a spinner draws far more often.
const KEYS: Duration = Duration::from_secs(6);
/// One whose line may be a question, as `Username:`, or may head what is
/// still to come.
const PERHAPS: Duration = Duration::from_secs(12);
/// How long nothing is printed before that itself is said.
pub const QUIET: Duration = Duration::from_secs(120);

/// How much a line looks like a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Like {
    Asked,
    Perhaps,
    Not,
}

/// Whether `line`, as printed so far, looks like a question.
fn like(line: &str) -> Like {
    let line = line.trim_end();
    let lower = line.to_lowercase();
    // The choice a person is offered, in brackets at its end: `[Y/n]`,
    // `(y/N)`, `(yes/no)`, npm's `(y)`, a default as `[1]`.
    let choice = |line: &str| {
        let line = line.trim_end_matches([':', '>', ' ', '?']);
        let open = match line.chars().last() {
            Some(']') => line.rfind('['),
            Some(')') => line.rfind('('),
            _ => None,
        };
        open.map(|at| line[at + 1..line.len() - 1].trim().to_owned())
    };
    let chosen = choice(&lower).is_some_and(|inside| {
        matches!(inside.as_str(), "y" | "n" | "yes" | "no") || inside.split(['/', '|']).map(str::trim).filter(|word| matches!(*word, "y" | "n" | "yes" | "no" | "a" | "q")).count() > 1
    });
    if line.is_empty() {
        Like::Not
    } else if line.ends_with('?') || chosen || lower.contains("press any key") || lower.contains("press return") || lower.contains("press enter") || lower.contains("(y/n)") || lower.contains("[y/n]") {
        Like::Asked
    } else if line.ends_with([':', '>', '❯', '›', '$', '#']) || choice(line).is_some_and(|inside| inside.parse::<u32>().is_ok()) {
        Like::Perhaps
    } else {
        Like::Not
    }
}

/// What a program that printed nothing for `still` asks, if it asks: the
/// line it asks with, empty where it printed none. `line` is what stands
/// before its cursor, and `above` the last line before that one.
pub fn asks(mode: Mode, still: Duration, line: &str, above: &str) -> Option<String> {
    let said = |line: &str| clipped(line.trim());
    let own = if line.trim().is_empty() { above } else { line };
    match mode {
        Mode::Hidden => (still >= HIDDEN).then(|| said(own)),
        Mode::Keys => (still >= KEYS).then(|| said(if like(line) == Like::Not && like(above) != Like::Not { above } else { own })),
        Mode::Lines => match like(line) {
            Like::Asked => (still >= ASKED).then(|| said(line)),
            Like::Perhaps => (still >= PERHAPS).then(|| said(line)),
            // Its question may have ended its line: one that ends in a
            // question mark is a question there too.
            Like::Not => (line.trim().is_empty() && still >= PERHAPS && like(above) == Like::Asked).then(|| said(above)),
        },
    }
}

/// A line of a program's as a row shows it: its end is what is asked.
fn clipped(line: &str) -> String {
    const MOST: usize = 120;
    let line: String = line.chars().filter(|c| !c.is_control()).collect();
    let long = line.chars().count();
    if long <= MOST { line } else { std::iter::once('…').chain(line.chars().skip(long - MOST)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(seconds: u64, line: &str) -> Option<String> {
        asks(Mode::Lines, Duration::from_secs(seconds), line, "")
    }

    #[test]
    fn a_question_is_one_that_looks_like_it_and_stands_still() {
        for line in ["Update now? [y/N] ", "Ok to proceed? (y) ", "Are you sure you want to continue connecting (yes/no/[fingerprint])? ", "Do you want to install Node 24?", "Press RETURN/ENTER to continue or any other key to abort:", "Install anyways? (Y/n): ", "Replace it [yes/no]: "] {
            assert_eq!(after(3, line).as_deref(), Some(line.trim()), "{line}");
            assert_eq!(after(2, line), None, "{line}");
        }
        // One that may only head what comes stands longer.
        for line in ["Username for 'https://github.com': ", "Which one [1]: ", "Choose > "] {
            assert_eq!((after(4, line), after(12, line).as_deref()), (None, Some(line.trim())), "{line}");
        }
        // A question that ended its line, and an empty one after it.
        assert_eq!(asks(Mode::Lines, Duration::from_secs(12), "", "Continue without it?").as_deref(), Some("Continue without it?"));
        assert_eq!(asks(Mode::Lines, Duration::from_secs(4), "", "Continue without it?"), None);
    }

    #[test]
    fn what_only_takes_long_is_no_question() {
        for line in ["Downloading 45%", "Downloading codex 0.180.0 (12.1 MB/45.0 MB)", "########            22.4%", "added 3 packages in 2s", "", "idealTree: timing idealTree Completed in 210ms", "npm warn deprecated node-domexception@1.0.0", "✓ Verified (sha256)", "Updating Codex (current)", "reify:codex: http fetch GET 200 https://registry.npmjs.org/@openai/codex 1400ms (cache miss)"] {
            assert_eq!(asks(Mode::Lines, Duration::from_secs(3600), line, "Updating Codex from 0.178.0:"), None, "{line}");
        }
    }

    #[test]
    fn a_password_and_a_menu_are_told_by_the_terminal() {
        let hidden = |ms: u64| asks(Mode::Hidden, Duration::from_millis(ms), "Password:", "");
        assert_eq!((hidden(500), hidden(1000).as_deref()), (None, Some("Password:")));
        // A spinner that hides typing draws on; a menu stands.
        let keys = |s: u64| asks(Mode::Keys, Duration::from_secs(s), "  2. No", "Update to the newest version?");
        assert_eq!((keys(3), keys(6).as_deref()), (None, Some("Update to the newest version?")));
        assert_eq!(asks(Mode::Keys, Duration::from_secs(9), "", "").as_deref(), Some(""));
        assert!([Mode::Lines, Mode::Hidden, Mode::Keys].into_iter().all(|mode| Mode::of(mode.word()) == mode));
    }

    #[test]
    fn a_long_line_keeps_its_end() {
        let asked = asks(Mode::Lines, Duration::from_secs(9), &format!("{} Go on? [y/N]", "word ".repeat(60)), "").unwrap();
        assert!(asked.starts_with('…') && asked.ends_with("Go on? [y/N]") && asked.chars().count() == 121, "{asked}");
    }
}
