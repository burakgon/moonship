//! This very Moonship as it brings itself up to date, of whichever kind it is
//! (ADR-0076): the app, the Linux package, or one program alone. For who
//! types `moonship update`, for the Terminal that a Core runs it in, and for
//! who asks from elsewhere how its version stands.

use super::{Lock, Source, Version, alone, cache, check, fetch, install, running_bundle, shared};
use std::fs;
use std::io::IsTerminal;
use std::path::PathBuf;

pub enum Own {
    Whole { bundle: PathBuf, source: Source },
    Alone(alone::Source),
}

/// What an update came to: the version there is now, and whether it was
/// there before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Brought {
    pub version: Version,
    pub same: bool,
}

impl Own {
    /// None that nobody's release made, or why. `stands_in`: where a build
    /// for tests has its releases from, and whom it trusts for them.
    pub fn find(stands_in: Option<&(String, String)>) -> Result<Own, String> {
        let told = super::stands_in_for();
        let stands_in = stands_in.or(told.as_ref());
        if let Some(source) = alone::Source::own(stands_in) {
            return Ok(Own::Alone(source));
        }
        let bundle = running_bundle().ok_or(super::ELSEWHERE)?;
        let source = Source::of(&bundle, stands_in).ok_or(super::BY_HAND)?;
        Ok(Own::Whole { bundle, source })
    }

    /// The newest version there is of it, this one where that is newer.
    pub fn newest(&self) -> Result<Version, String> {
        let newest = match self {
            Own::Whole { source, .. } => check(source)?.map(|release| release.version),
            Own::Alone(source) => Some(source.newest()?),
        };
        Ok(newest.map_or_else(Version::current, |newest| newest.max(Version::current())))
    }

    /// Brings the newest to the place of this one, where it is newer, and has
    /// the Keeper and the Core go on as it. `told` hears which it is before
    /// it comes. Another update that goes on is waited for, or, unless this
    /// one `waits`, in its way.
    pub fn bring(&self, waits: bool, told: impl FnOnce(Version)) -> Result<Brought, String> {
        let (bundle, source) = match self {
            Own::Whole { bundle, source } => (bundle, source),
            Own::Alone(source) => return source.bring(waits, told),
        };
        let Some(release) = check(source)? else { return Ok(Brought { version: Version::current(), same: true }) };
        told(release.version);
        let cache = cache();
        let _lock = Lock::of(&cache, waits)?;
        // A window brought it while this one waited.
        if let Some(version) = source.replacement(bundle) {
            return Ok(Brought { version, same: false });
        }
        let ready = fetch(source, &release, &cache, bundle)?;
        shared::tells("Installing…");
        let version = install(source, &ready, bundle, release.version)?;
        let _ = fs::remove_dir_all(cache.join(release.version.to_string()));
        Ok(Brought { version, same: false })
    }
}

/// `moonship update`, or with `check_only` `moonship update --check`.
pub fn run_command(check_only: bool) -> Result<(), String> {
    let own = Own::find(None)?;
    let current = Version::current();
    if check_only {
        match own.newest()? {
            newest if newest > current => println!("Moonship {newest} is out; this is {current}"),
            _ => println!("Moonship {current} is the newest"),
        }
        return Ok(());
    }
    shared::aloud(std::io::stdout().is_terminal());
    let brought = own.bring(false, |_| ());
    shared::tells("");
    let brought = brought?;
    let version = brought.version;
    match own {
        _ if brought.same => println!("Moonship {version} is the newest"),
        Own::Whole { .. } => println!("Moonship {version} is installed: every Terminal runs on in it, and the App takes it on when opened again"),
        Own::Alone(_) => println!("Moonship {version} is installed: every Terminal runs on in it"),
    }
    Ok(())
}
