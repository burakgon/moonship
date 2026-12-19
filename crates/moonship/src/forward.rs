//! This computer's Core brought forward as the App starts (0.29). An update
//! puts its version in place and asks the Core to hand off to it (ADR-0005);
//! where that Handoff failed, the Core goes on with the version before, and
//! nothing but `moonship handoff` asked again: quitting the App leaves the
//! Core running. So the App, as it starts, asks the Core which version it
//! runs and, where that is older than its own and the file the Core would
//! run is the very file the App runs from, asks the Handoff once, off the
//! window's thread and showing nothing. The Core's own check
//! (`handoff::check`) still refuses what cannot take it over; a refusal, or
//! anything else gone wrong, leaves everything as it was, and is one line in
//! the log.

use crate::runtime::Runtime;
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
/// runs, and the Handoff where it is older and would run this App's file.
/// Never another computer's: only the socket of this one's runtime, and no
/// Core started where none runs, as one the App starts is of its version.
pub fn at_start() -> Forward {
    static ASKED: AtomicBool = AtomicBool::new(false);
    if ASKED.swap(true, Ordering::AcqRel) {
        return Forward::Current;
    }
    let Ok(Some(mut core)) = crate::cli::local_connection(false) else { return Forward::Current };
    let _ = core.set_read_timeout(Some(TOLD));
    let _ = core.set_write_timeout(Some(TOLD));
    let Some(was) = older(crate::cli::exchange(&mut core, &Request::CoreVersion).ok()) else { return Forward::Current };
    let left = |why: &str| Forward::Left(format!("moonship: the Terminals of this computer stay on {was}: {why}"));
    let runtime = Runtime::locate();
    let pid = std::fs::read_to_string(runtime.pid_file()).ok().and_then(|text| text.trim().parse::<Pid>().ok());
    let ours = std::env::current_exe().and_then(|exe| exe.canonicalize());
    let Some(pid) = pid else { return left("its Core tells no process") };
    let ours = match ours {
        Ok(ours) => ours,
        Err(e) => return left(&format!("this App cannot tell its own file: {e}")),
    };
    if let Err(why) = runs(&sys::arguments(pid), &ours) {
        return left(&why);
    }
    let _ = core.set_read_timeout(Some(HANDED));
    match crate::cli::exchange(&mut core, &Request::Handoff) {
        Ok(Reply::Done) => Forward::Done(format!("moonship: the Terminals of this computer moved from {was} to {} as the App started", Version::current())),
        Ok(Reply::Failed { reason }) => left(&reason),
        Ok(_) => left("the Core answered the Handoff oddly"),
        Err(e) => left(&format!("the Core did not answer the Handoff: {e}")),
    }
}

/// The version the Core told, as the log names it, where it is older than
/// this one. A Core of before 0.29 does not know the request, and is.
fn older(told: Option<Reply>) -> Option<String> {
    match told? {
        Reply::Text { text } => Version::parse(text.trim()).filter(|version| *version < Version::current()).map(|version| format!("Moonship {version}")),
        Reply::Failed { reason } if reason == "malformed request" => Some("a Moonship before 0.29".into()),
        _ => None,
    }
}

/// Whether a Core started as `arguments` would hand off to `ours`, this
/// App's own file with its links followed. The Keeper starts a Core as
/// `[file, "core"]`, and each Handoff runs it so again, so that its first
/// argument is the file it hands off to: the same, its links followed, as
/// this App's. A development build, which runs from a folder of its own,
/// so changes nothing beside an installed Core; and on Linux the App's own
/// file is read through `/proc/self/exe`, which names the file it runs,
/// so that once that file was replaced it is none at that path.
fn runs(arguments: &[String], ours: &Path) -> Result<(), String> {
    let [file, role] = arguments else { return Err("its Core cannot be read as one".into()) };
    if role != "core" {
        return Err("the process its Core tells is not one".into());
    }
    let theirs = Path::new(file).canonicalize().map_err(|e| format!("the file its Core runs is not there: {e}"))?;
    if theirs != ours {
        return Err(format!("its Core runs {}, and this App {}", theirs.display(), ours.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_core_is_older_by_the_version_it_tells_or_by_not_knowing_the_question() {
        let text = |text: &str| Some(Reply::Text { text: text.into() });
        assert_eq!(older(text("0.0.1")), Some("Moonship 0.0.1".into()));
        assert_eq!(older(text("0.1.0\n")), Some("Moonship 0.1.0".into()));
        assert_eq!(older(Some(Reply::Failed { reason: "malformed request".into() })), Some("a Moonship before 0.29".into()));
        // The same version, a newer one, one that does not read, another
        // refusal, an answer of another kind or none: nothing is handed off.
        let current = Version::current().to_string();
        for told in [text(&current), text("99.0.0"), text("0.28"), text(""), Some(Reply::Failed { reason: "no".into() }), Some(Reply::Done), None] {
            let said = format!("{told:?}");
            assert_eq!(older(told), None, "{said}");
        }
    }

    #[test]
    fn a_core_hands_off_only_to_the_file_this_app_runs_from() {
        let dir = std::env::temp_dir().join(format!("moonship-forward-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("installed")).unwrap();
        std::fs::create_dir_all(dir.join("build")).unwrap();
        let (installed, build) = (dir.join("installed/moonship"), dir.join("build/moonship"));
        std::fs::write(&installed, b"").unwrap();
        std::fs::write(&build, b"").unwrap();
        std::os::unix::fs::symlink(&installed, dir.join("link")).unwrap();
        let ours = installed.canonicalize().unwrap();
        let core = |file: &Path| vec![file.display().to_string(), "core".to_owned()];
        assert_eq!(runs(&core(&installed), &ours), Ok(()));
        // Started through a link to the same file.
        assert_eq!(runs(&core(&dir.join("link")), &ours), Ok(()));
        // A development build beside an installed Core, a file gone, and
        // what is no Core: each stays as it is.
        assert!(runs(&core(&installed), &build.canonicalize().unwrap()).unwrap_err().contains("this App"));
        assert!(runs(&core(&dir.join("gone")), &ours).is_err());
        assert!(runs(&[installed.display().to_string(), "keeper".into()], &ours).is_err());
        assert!(runs(&[installed.display().to_string()], &ours).is_err());
        assert!(runs(&[], &ours).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
