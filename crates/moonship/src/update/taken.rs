//! The Core goes on as the version that was put in its place (ADR-0005), and
//! whether it did is asked of the Core: what is installed and what runs are two
//! things (ADR-0095). A Core can refuse, as with a full disk or on a computer
//! too busy to answer, and goes on as it was. The next who looks finds that
//! only this is left.

use super::{Lock, Version, back};
use crate::runtime::Runtime;
use crate::wire::{Reply, Request};
use crate::{before, cli};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long the Core has to say which version it runs.
const TOLD: Duration = Duration::from_secs(5);
/// How long a Handoff may take: the Core and the Keeper each have the new
/// version look at what it is handed first.
const HANDED: Duration = Duration::from_secs(60);

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    /// None runs, and the next one is of that version.
    Nobody,
    /// It was of it before.
    Already,
    Now,
    /// The Moonship that runs is another one, which stands there, and of that
    /// version: what is installed here is nothing to it.
    Another(PathBuf, Option<Version>),
    /// It goes on as the version before, and why.
    Waits(String),
    /// It could not start here, and what runs is the one before again.
    Fell,
}

enum Core {
    None,
    Another(PathBuf, Option<Version>),
    /// Of the program asked for, and its version, which those of before 0.29 do
    /// not tell.
    Ours(UnixStream, Option<Version>),
}

/// The Core of this computer, and whether `program` is its program: that is the
/// one its Keeper goes on from, which hands off to it. It can be where the
/// version before was set aside.
fn core(program: &Path) -> Result<Core, String> {
    let silent = |e: std::io::Error| format!("the Moonship that runs does not answer: {e}");
    let Some(mut core) = cli::local_connection(false).map_err(silent)? else { return Ok(Core::None) };
    core.set_read_timeout(Some(TOLD)).and_then(|()| core.set_write_timeout(Some(TOLD))).map_err(silent)?;
    let version = match cli::exchange(&mut core, &Request::CoreVersion).map_err(silent)? {
        Reply::Text { text } => before::said(&text),
        _ => None,
    };
    let another = crate::program::another(&Runtime::locate(), program).filter(|theirs| !back::was_set_aside(theirs, program));
    Ok(another.map_or(Core::Ours(core, version), |theirs| Core::Another(theirs, version)))
}

/// The version of the Core that runs `program`: none where none does, or one
/// that does not say.
pub fn runs(program: &Path) -> Result<Option<Version>, String> {
    Ok(match core(program)? {
        Core::Ours(_, version) => version,
        Core::None | Core::Another(..) => None,
    })
}

/// Has the Core that runs `program` go on as what stands there now, which is
/// `version`. Whoever put it there has the place by `held` until that is over.
/// Why it did not is kept for who asks later.
pub fn take_on(held: Option<Lock>, program: &Path, version: Version) -> Taken {
    let taken = asked(held, program, version).unwrap_or_else(Taken::Waits);
    back::keep_why(program, if let Taken::Waits(why) = &taken { why } else { "" });
    back::keep_before(program);
    taken
}

fn asked(held: Option<Lock>, program: &Path, version: Version) -> Result<Taken, String> {
    let runtime = Runtime::locate();
    // Before the first word to it: whoever asks names the program it runs itself
    // (`cli::local_connection`), and that of an installer is in the folder that
    // was unpacked, which goes.
    crate::program::offer(&runtime, program);
    let mut core = match core(program)? {
        Core::None => return Ok(Taken::Nobody),
        Core::Another(file, runs) => return Ok(Taken::Another(file, runs)),
        // One whose own program is gone goes on from this one, also where both
        // are of one version.
        Core::Ours(_, Some(runs)) if runs == version && crate::program::of_keeper(&runtime).is_some() => return Ok(Taken::Already),
        Core::Ours(core, _) => core,
    };
    let _ = core.set_read_timeout(Some(HANDED));
    let broke = match cli::exchange(&mut core, &Request::Handoff) {
        Ok(Reply::Done) => None,
        Ok(Reply::Failed { reason }) => return Err(reason),
        Ok(_) => return Err("the Moonship that runs answered oddly".into()),
        Err(e) => Some(format!("the Moonship that runs does not answer: {e}")),
    };
    drop(core);
    if broke.is_some() {
        // It went on, and ended or hung as the new one. The Keeper begins
        // another then, and the one before needs the place for that.
        drop(held);
    }
    // What it is now says only it.
    let until = Instant::now() + HANDED;
    let now = loop {
        match runs(program) {
            Ok(Some(now)) => break Some(now),
            _ if Instant::now() > until => break None,
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    match now {
        Some(now) if now == version => Ok(Taken::Now),
        _ if back::fell(version) => Ok(Taken::Fell),
        now => Err(broke.unwrap_or_else(|| format!("it says that it is done, and runs {}", now.map_or("another version".into(), |now| now.to_string())))),
    }
}

/// What every installer does once `version` stands at `place`, which it has by
/// `held`: what Moonship put among the agents' files is of it, and the Core goes
/// on as it.
pub fn follow(held: Lock, place: &Path, version: Version) -> Taken {
    let program = back::program_in(place);
    // The new version knows what it writes there. That it cannot must not keep
    // the Core: it is done again as the App opens.
    let refreshed = Command::new(&program).args(["skill", "refresh"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if !refreshed.is_ok_and(|status| status.success()) {
        eprintln!("moonship: could not refresh skills, will retry on next launch");
    }
    take_on(Some(held), &program, version)
}

/// That `version` is there and the Core goes on as another, for a person: what
/// happened, why, and what they can do.
pub fn says_it_waits(version: Version, why: &str) -> String {
    let why = if why.is_empty() { "it did not say why" } else { why.trim_end_matches('.') };
    format!("Moonship {version} is installed and waits to be taken on, as the one that runs could not go on as it: {why}. Update asks it again.")
}
