//! This very Moonship as it brings itself up to date, of whichever kind it is
//! (ADR-0076): the app, the Linux package, or one program alone. For who
//! types `moonship update`, for the Terminal that a Core runs it in, and for
//! who asks from elsewhere how its version stands.

use super::taken::{self, Taken};
use super::{Lock, Source, Version, alone, back, cache, check, fetch, install, running_bundle, shared};
use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

pub enum Own {
    Whole { bundle: PathBuf, source: Source },
    Alone(alone::Source),
}

/// What an update came to: the version there is now, whether that was there
/// before, and where the Moonship stands that runs in place of it, if that is
/// another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brought {
    pub version: Version,
    pub same: bool,
    pub another: Option<PathBuf>,
}

/// What `taken` makes of an update to `version`, which is there, and was
/// before where it is the `same`.
pub(super) fn brought(version: Version, taken: Taken, same: bool) -> Result<Brought, String> {
    let (same, another) = match taken {
        Taken::Waits(why) => return Err(taken::says_it_waits(version, &why)),
        Taken::Fell => return Err(back::says_it_fell(version)),
        Taken::Another(file, _) => (same, Some(file)),
        Taken::Now => (false, None),
        Taken::Nobody | Taken::Already => (same, None),
    };
    Ok(Brought { version, same, another })
}

/// The newest stands at `place`: what can be left to do is that the Core goes
/// on as it, where that refused before.
pub(super) fn only_taken_on(place: &Path, version: Version) -> Result<Brought, String> {
    // Nobody puts another one there meanwhile, and who cannot write there does
    // not either.
    brought(version, taken::take_on(Lock::at(place).ok(), &back::program_in(place), version), true)
}

/// The same for one that nobody's release made, or that whoever installed it
/// updates: where the Core runs an older one than stands here, and only that.
pub fn only_waits() -> Option<Result<Brought, String>> {
    let program = crate::beside::own().ok()?;
    let waits = taken::runs(program).ok()?? < Version::current();
    waits.then(|| only_taken_on(&running_bundle().unwrap_or_else(|| program.to_owned()), Version::current()))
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
    /// it comes, and may say why it is not to. Another update that goes on is
    /// waited for, or, unless this one `waits`, in its way.
    pub fn bring(&self, waits: bool, told: impl FnOnce(Version) -> Result<(), String>) -> Result<Brought, String> {
        let (bundle, source) = match self {
            Own::Whole { bundle, source } => (bundle, source),
            Own::Alone(source) => return source.bring(waits, told),
        };
        let Some(release) = check(source)? else { return only_taken_on(bundle, Version::current()) };
        told(release.version)?;
        let cache = cache();
        let _lock = Lock::of(&cache, waits)?;
        // A window brought it while this one waited.
        if let Some(version) = source.replacement(bundle) {
            return only_taken_on(bundle, version).map(|brought| Brought { same: false, ..brought });
        }
        let ready = fetch(source, &release, &cache, bundle)?;
        shared::tells("Installing…");
        let taken = install(source, &ready, bundle, release.version)?;
        let _ = fs::remove_dir_all(cache.join(release.version.to_string()));
        brought(release.version, taken, false)
    }
}

/// `moonship update`, or with `check_only` `moonship update --check`.
pub fn run_command(check_only: bool) -> Result<(), String> {
    let current = Version::current();
    let own = match Own::find(None) {
        Ok(own) => own,
        Err(why) => {
            let Some(waited) = (!check_only).then(only_waits).flatten() else { return Err(why) };
            println!("Moonship {} is installed: every Terminal runs on in it", waited?.version);
            return Ok(());
        }
    };
    if check_only {
        match own.newest()? {
            newest if newest > current => println!("Moonship {newest} is out; this is {current}"),
            _ => println!("Moonship {current} is the newest"),
        }
        return Ok(());
    }
    shared::aloud(std::io::stdout().is_terminal());
    let brought = own.bring(false, |_| Ok(()));
    shared::tells("");
    let brought = brought?;
    let version = brought.version;
    match own {
        _ if brought.same => println!("Moonship {version} is the newest"),
        _ if let Some(file) = &brought.another => println!("Moonship {version} is installed. The terminals go on in the Moonship at {}, which is another one", file.display()),
        Own::Whole { .. } => println!("Moonship {version} is installed: every Terminal runs on in it, and the App takes it on when opened again"),
        Own::Alone(_) => println!("Moonship {version} is installed: every Terminal runs on in it"),
    }
    Ok(())
}
