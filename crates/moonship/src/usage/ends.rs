//! When a login ends, as Claude Code's own `auth status` tells it: that of a
//! plan ends a month after it was made at the latest, however much it is
//! used, and is then made anew on each computer by itself. Only that time is
//! taken from the answer. It is kept beside the reading of what the plan has
//! left, and asked with it: once a day, and each hour in the login's last
//! days, so that one made anew in a Terminal is soon seen.

use super::{J, Run, Runs};
use std::path::Path;
use std::time::Instant;

/// The first Claude Code that tells it.
const SINCE: (u32, u32, u32) = (2, 1, 318);
/// How long what it told is told again, and how long in a login's last days.
const KEPT: u64 = 24 * 3600;
const KEPT_LAST: u64 = 3600;
/// How long before its end a login is in its last days: where accounts are
/// listed it says so then.
pub const LAST: u64 = 3 * 86_400;

/// Whether the Claude Code of `version` tells it. One of long before is not
/// asked at all: it would take the words for a message.
pub(super) fn tells(version: &str) -> bool {
    let mut parts = version.split(['.', '-', ' ']).map(|part| part.parse::<u32>().ok());
    let mut part = || parts.next().flatten();
    part().zip(part()).zip(part()).is_some_and(|((major, minor), patch)| (major, minor, patch) >= SINCE)
}

/// When it was asked last, and the end it told then: 0 where it told none.
fn read(file: &Path) -> Option<(u64, u64)> {
    let text = super::read_kept(file)?;
    let (read, end) = text.trim_end().split_once(' ')?;
    Some((read.parse().ok()?, end.parse().ok()?))
}

/// The end kept in `file`, while it is still ahead.
pub(super) fn kept(file: &Path) -> Option<u64> {
    read(file).map(|(_, end)| end).filter(|end| *end > super::now())
}

/// Whether what was `read` then, with that `end`, is asked anew at `now`.
fn old(read: u64, end: u64, now: u64) -> bool {
    let last = end != 0 && end < now + LAST + 86_400;
    now.saturating_sub(read) >= if last { KEPT_LAST } else { KEPT }
}

/// What `said`, the answer of `auth status`, tells of its end.
fn told(said: &str) -> Option<u64> {
    super::seconds(J::parse(said)?.get("loginExpiresAt"))
}

/// Asks it anew where what `file` keeps is old, or wherever it was asked for
/// `fresh`. Blocks for a second or so.
pub(super) fn ask(runs: &Runs, parent: &Path, file: &Path, fresh: bool) {
    let now = super::now();
    if !fresh && read(file).is_some_and(|(read, end)| !old(read, end, now)) {
        return;
    }
    let Ok(mut command) = super::command(Path::new(&runs.program), &runs.env) else { return };
    command.args(["auth", "status"]);
    let Ok(mut run) = Run::start(command, parent, false) else { return };
    let Ok((said, _)) = run.end(Instant::now() + super::LIMIT) else { return };
    let partial = file.with_extension(format!("ends-{}", std::process::id()));
    if std::fs::write(&partial, format!("{now} {}\n", told(&said).unwrap_or(0))).and_then(|()| std::fs::rename(&partial, file)).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_claude_code_that_tells_a_logins_end_is_asked_for_it() {
        for version in ["2.1.318", "2.1.358", "2.2.0", "3.0.0", "2.1.400-beta.1"] {
            assert!(tells(version), "{version}");
        }
        for version in ["2.1.317", "2.0.900", "1.9.999", "", "2.1", "new"] {
            assert!(!tells(version), "{version}");
        }
    }

    #[test]
    fn the_end_is_taken_from_the_answer_and_nothing_else() {
        let said = r#"{"loggedIn": true, "authMethod": "claude.ai", "email": "alex@example.com", "loginExpiresAt": "2027-01-24T11:58:10.129Z"}"#;
        assert_eq!(told(said), Some(1_800_791_890));
        assert_eq!(told(r#"{"loggedIn": true, "authMethod": "api_key"}"#), None);
        assert_eq!(told("Unknown command: auth"), None);
    }

    #[test]
    fn it_is_asked_once_a_day_and_each_hour_in_its_last_days() {
        let day = 86_400;
        let now = 100 * day;
        assert!(!old(now - 23 * 3600, now + 20 * day, now));
        assert!(old(now - day, now + 20 * day, now));
        assert!(!old(now - 1800, now + 2 * day, now));
        assert!(old(now - 3600, now + 2 * day, now));
        // One that told none is asked again a day later.
        assert!(!old(now - 3600, 0, now) && old(now - day, 0, now));
    }
}
