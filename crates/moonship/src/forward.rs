//! This computer's Core brought forward as the App starts (0.29). An update
//! puts its version in place and asks the Core to hand off to it (ADR-0005);
//! where that Handoff failed, the Core goes on with the version before, and
//! nothing but `moonship handoff` asked again: quitting the App leaves the
//! Core running. So the App, as it starts, asks the Core which version it
//! runs and, where that is older than its own and the program the Core would
//! run is the very file the App runs from, asks the Handoff once, off the
//! window's thread and showing nothing. So it does for a Core of its own
//! version whose file somebody moved since: what that begins by its path does
//! not begin any more. The Core's own check (`handoff::check`) still refuses
//! what cannot take it over; a refusal, or anything else gone wrong, leaves
//! everything as it was, and is one line in the log.

use crate::before;
use crate::program;
use crate::runtime::Runtime;
use crate::sys::Waits as _;
use crate::sys::{self, Pid};
use crate::update::Version;
use crate::wire::{Reply, Request};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// How long the Core has to say which version it runs.
const TOLD: Duration = Duration::from_secs(3);
/// How long a Handoff may take: the Core and the Keeper each have the new
/// version check what it is handed for up to five seconds.
const HANDED: Duration = Duration::from_secs(60);

/// What the App's start did of this computer's Core.
#[derive(Debug, PartialEq, Eq)]
pub enum Forward {
    /// None runs, or it runs this version or a newer one, or this start
    /// asked already: nothing to do, and nothing to say.
    Current,
    /// Handed off to this version: what the log says of it.
    Done(String),
    /// Older, and left as it is: what the log says of it.
    Left(String),
}

/// Asks this computer's Core, once in this process's life, which version it
/// runs, and the Handoff where it is older, or its file was moved, and it would
/// run this App's. Never where this version has fallen here: that one runs
/// which can.
/// Never another computer's: only the socket of this one's runtime, and no
/// Core started where none runs, as one the App starts is of its version.
/// `heard` is told what it says of its version.
pub fn at_start(heard: impl FnOnce(&str)) -> Forward {
    static ASKED: AtomicBool = AtomicBool::new(false);
    if ASKED.swap(true, Ordering::AcqRel) {
        return Forward::Current;
    }
    let Ok(Some(mut core)) = crate::cli::local_connection(false) else { return Forward::Current };
    let _ = core.reads_within(Some(TOLD));
    let _ = core.writes_within(Some(TOLD));
    let Ok(told) = crate::cli::exchange(&mut core, &Request::CoreVersion) else { return Forward::Current };
    if let Reply::Text { text } = &told {
        heard(text);
    }
    let runtime = Runtime::locate();
    let moved = || Some(&told).filter(|told| is_current(told)).and_then(|_| left_behind(&runtime));
    let Some(was) = older(&told).or_else(moved) else { return Forward::Current };
    let left = |why: &str| Forward::Left(format!("moonship: the Terminals of this computer stay on {was}: {why}"));
    // On Linux the App's own file is read through `/proc/self/exe`, which names
    // the file it runs: once that was replaced, none is at that path.
    let ours = match std::env::current_exe().and_then(|exe| exe.canonicalize()) {
        Ok(ours) => ours,
        Err(e) => return left(&format!("this App cannot tell its own file: {e}")),
    };
    // So a development build, which runs from a folder of its own, changes
    // nothing beside an installed Moonship.
    if let Some(theirs) = program::another(&runtime, &ours) {
        return left(&format!("it goes on from {}, and this App is {}", theirs.display(), ours.display()));
    }
    if !before::may_come(Version::current()) {
        return left("this version could not start here");
    }
    let _ = core.reads_within(Some(HANDED));
    match crate::cli::exchange(&mut core, &Request::Handoff) {
        Ok(Reply::Done) => Forward::Done(format!("moonship: the Terminals of this computer moved from {was} to {} as the App started", Version::current())),
        Ok(Reply::Failed { reason }) => left(&reason),
        Ok(_) => left("the Core answered the Handoff oddly"),
        Err(e) => left(&format!("the Core did not answer the Handoff: {e}")),
    }
}

fn is_current(told: &Reply) -> bool {
    matches!(told, Reply::Text { text } if before::said(text) == Some(Version::current()))
}

/// The version the Core told, as the log names it, where it is older than
/// this one. A Core of before 0.29 does not know the request, and is.
fn older(told: &Reply) -> Option<String> {
    match told {
        Reply::Text { text } => before::said(text).filter(|version| *version < Version::current()).map(|version| format!("Moonship {version}")),
        Reply::Failed { reason } if reason == "malformed request" => Some("a Moonship before 0.29".into()),
        _ => None,
    }
}

/// What the Core of `runtime` was begun from, where nothing is there any more.
fn left_behind(runtime: &Runtime) -> Option<String> {
    let core: Pid = std::fs::read_to_string(runtime.pid_file()).ok()?.trim().parse().ok()?;
    let begun = sys::arguments(core).into_iter().next()?;
    (!Path::new(&begun).exists()).then(|| format!("the Moonship that was at {begun}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_core_is_older_by_the_version_it_tells_or_by_not_knowing_the_question() {
        let text = |text: &str| Reply::Text { text: text.into() };
        assert_eq!(older(&text("0.0.1")), Some("Moonship 0.0.1".into()));
        assert_eq!(older(&text("0.1.0\n")), Some("Moonship 0.1.0".into()));
        assert_eq!(older(&text("0.1.0\nMoonship 0.2.0 could not start.")), Some("Moonship 0.1.0".into()));
        assert_eq!(older(&Reply::Failed { reason: "malformed request".into() }), Some("a Moonship before 0.29".into()));
        // The same version, a newer one, one that does not read, another
        // refusal or an answer of another kind: nothing is handed off.
        let current = Version::current().to_string();
        for told in [text(&current), text("99.0.0"), text("0.28"), text(""), Reply::Failed { reason: "no".into() }, Reply::Done] {
            assert_eq!(older(&told), None, "{told:?}");
            assert_eq!(is_current(&told), told == text(&current), "{told:?}");
        }
    }

    #[test]
    fn a_core_whose_file_was_moved_is_left_behind() {
        use std::os::unix::process::CommandExt;
        let runtime = Runtime { dir: std::env::temp_dir().join(format!("moonship-forward-{}", std::process::id())) };
        runtime.ensure_private().unwrap();
        // None runs here.
        assert_eq!(left_behind(&runtime), None);
        let begun = runtime.dir.join("moonship");
        std::fs::write(&begun, b"").unwrap();
        let mut core = std::process::Command::new("/bin/sleep").arg0(&begun).arg("60").spawn().unwrap();
        std::fs::write(runtime.pid_file(), core.id().to_string()).unwrap();
        assert_eq!(left_behind(&runtime), None);
        std::fs::rename(&begun, runtime.dir.join("moved")).unwrap();
        assert_eq!(left_behind(&runtime), Some(format!("the Moonship that was at {}", begun.display())));
        core.kill().unwrap();
        core.wait().unwrap();
        std::fs::remove_dir_all(&runtime.dir).unwrap();
    }
}
