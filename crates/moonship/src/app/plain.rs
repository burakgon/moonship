//! An App that twice in a row ended as it opened opens the next time without
//! what it can do without, and says so (ADR-0097). From inside nobody can tell
//! which part of it that was: the session in front, a page of the browser, what
//! another computer tells. A window with the list in it is one from which a
//! person goes on, and in which a version that is mended reaches them. Should
//! that one end as well, something in the list itself may be what ends it, and
//! the next draws it bare: with plain letters alone, in the system's own fonts.
//!
//! How often it was so stands in `opens` beside the layout, until a start has
//! stood for a minute.

use crate::chat::js::J;
use crate::store::{New, Store};
use crate::sys;
use crate::update::Version;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// After so many that ended as they opened the next one is plain.
const FALLS: u32 = 2;
/// Has an App in a test count its starts, and stand after so many milliseconds.
const STAND_IN: &str = "MOONSHIP_TEST_OPENS";

/// What is kept: how many starts of a version in a row ended as they opened,
/// whether a plain one was among them, and the last one, of which it is not
/// known yet; nobody where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Opens {
    version: Version,
    falls: u32,
    plain_fell: bool,
    by: (sys::Pid, u64),
}

/// This start: what was kept with it, and since when it runs.
static THIS: OnceLock<(Opens, Instant)> = OnceLock::new();
/// Whether it is over that this start can end as it opens.
static STOOD: AtomicBool = AtomicBool::new(false);
static DREW: AtomicBool = AtomicBool::new(false);
/// Whether it is noted that this start opens: where the disk did not take that,
/// the next one begins as this one did.
static NOTED: AtomicBool = AtomicBool::new(false);

impl Opens {
    fn read(bytes: &[u8]) -> Option<Opens> {
        let told = J::parse(std::str::from_utf8(bytes).ok()?)?;
        let number = |key: &str| told.num(key).filter(|n| *n >= 0.).unwrap_or_default();
        let by = (number("process") as sys::Pid, number("since") as u64);
        Some(Opens { version: Version::parse(told.str("version")?)?, falls: number("falls") as u32, plain_fell: told.flag("plainFell"), by })
    }

    fn bytes(&self) -> Vec<u8> {
        let told = J::obj().with("version", self.version.to_string()).with("falls", u64::from(self.falls)).with("plainFell", self.plain_fell);
        told.with("process", self.by.0 as f64).with("since", self.by.1).text().into_bytes()
    }

    /// The start `me` of `version`, after what was kept. None where another App
    /// runs beside it, which tells of itself. One that went with the computer,
    /// which started at `boot`, ended as anything does then. And whatever ended
    /// another version is no reason to begin this one without anything.
    fn next(kept: Option<Opens>, version: Version, me: (sys::Pid, u64), boot: u64, lives: impl Fn((sys::Pid, u64)) -> bool) -> Option<Opens> {
        let Some(kept) = kept.filter(|kept| kept.version == version) else {
            return Some(Opens { version, falls: 0, plain_fell: false, by: me });
        };
        if kept.by.0 > 0 && lives(kept.by) {
            return None;
        }
        let fell = kept.by.0 > 0 && kept.by.1 >= boot;
        Some(Opens { version, falls: kept.falls.saturating_add(u32::from(fell)), plain_fell: kept.plain_fell || fell && kept.plain(), by: me })
    }

    fn plain(&self) -> bool {
        self.falls >= FALLS
    }

    fn bare(&self) -> bool {
        self.plain() && self.plain_fell
    }

    /// Whether the next one opens with less than this, and may stand.
    fn has_another(&self) -> bool {
        !self.bare()
    }

    /// What is kept of this start once it can end as it opens no more: it
    /// `stood`, or was quit before that, which says nothing. After a plain one
    /// the next has everything again, and should that one fall, the one after it
    /// is plain at once, or bare. None where there is nothing to keep.
    fn over(&self, stood: bool) -> Option<Opens> {
        let falls = match (self.plain(), stood) {
            (true, _) => FALLS - 1,
            (false, true) => 0,
            (false, false) => self.falls,
        };
        (falls > 0).then_some(Opens { falls, by: (0, 0), ..*self })
    }
}

fn store() -> Option<Store> {
    Some(Store::new(crate::restore::path()?.with_file_name("opens")).quick())
}

fn lives((pid, since): (sys::Pid, u64)) -> bool {
    sys::process(pid).is_some_and(|process| process.started == since)
}

/// How long a start has to stand, in a test.
fn stand_in() -> Option<Duration> {
    let told = cfg!(debug_assertions).then(|| std::env::var(STAND_IN).ok()).flatten()?;
    told.parse().ok().map(Duration::from_millis)
}

/// Called as the program begins, after a version that does not come up here
/// gave its place back: counts a start of the main window.
pub fn begins(args: &[&str]) {
    let counts = match args {
        ["app", "--control", ..] => stand_in().is_some(),
        [] => crate::bundled() && !crate::update::back::no_screen(),
        ["app"] => !crate::update::back::no_screen(),
        ["app", link] => link.contains("://") && !crate::update::back::no_screen(),
        _ => false,
    };
    if !counts {
        return;
    }
    if stand_in().is_none()
        && let Some(bundle) = crate::update::running_bundle()
    {
        crate::crash::opens_again(&bundle);
    }
    let Some(this) = counted() else { return };
    if this.bare() {
        desktop::font::only_plain_letters();
    }
    if opens_again() == Some(true) {
        crate::crash::opens_again_whatever_ends_it();
    }
}

/// Counts this start and notes it. None where it counts none.
fn counted() -> Option<Opens> {
    let store = store()?;
    let pid = std::process::id() as sys::Pid;
    let me = (pid, sys::process(pid).map_or(0, |process| process.started));
    // What the disk does not take counts all the same for this start.
    let mut this = None;
    let kept = store.change(
        |bytes| Opens::read(bytes).is_some(),
        |held| {
            this = Opens::next(held.and_then(Opens::read), Version::current(), me, sys::booted_at().unwrap_or(0), lives);
            Ok((this.map_or(New::Same, |this| New::Bytes(this.bytes())), ()))
        },
    );
    if let Err(why) = &kept {
        eprintln!("moonship: it is not noted that Moonship opens: {why}");
    }
    NOTED.store(kept.is_ok(), Ordering::Release);
    let _ = THIS.set((this?, Instant::now()));
    this
}

/// Whether this App opens without what it can do without.
pub fn is() -> bool {
    THIS.get().is_some_and(|(this, _)| this.plain())
}

/// Whether it draws its list bare beside that.
pub fn bare() -> bool {
    THIS.get().is_some_and(|(this, _)| this.bare())
}

/// Whether an App is to be opened again that an error ends now: once more as it
/// was, then plain, and then bare. None where that is no matter of its opening:
/// it stood, or counts no starts. One that is new here leaves it to who put it
/// there. And none follows one that is not noted, as on a full disk: each would
/// begin as the first, and a person have a window that comes and goes without end.
pub fn opens_again() -> Option<bool> {
    let (this, _) = THIS.get().filter(|_| !STOOD.load(Ordering::Acquire))?;
    Some(NOTED.load(Ordering::Acquire) && this.has_another() && !crate::update::back::rises())
}

/// Its window has drawn: from a minute after it began it has opened. A window
/// that never draws is one that hangs, however long somebody waits before it.
pub fn drew() {
    let Some((_, began)) = THIS.get().filter(|_| !DREW.swap(true, Ordering::AcqRel)) else { return };
    let rests = stand_in().unwrap_or(crate::crash::RAN).saturating_sub(began.elapsed());
    std::thread::spawn(move || {
        std::thread::sleep(rests);
        over(true);
    });
}

/// It is quit in good order.
pub fn leaves() {
    over(false);
}

fn over(stood: bool) {
    let Some((this, _)) = THIS.get().filter(|_| !STOOD.swap(true, Ordering::AcqRel)) else { return };
    sys::heir::leaves_nobody();
    let after = this.over(stood);
    let kept = store().map(|store| {
        store.change(
            |bytes| Opens::read(bytes).is_some(),
            |held| {
                let own = held.and_then(Opens::read).is_some_and(|kept| kept.by == this.by);
                Ok((if !own { New::Same } else { after.map_or(New::Gone, |after| New::Bytes(after.bytes())) }, ()))
            },
        )
    });
    if let Some(Err(why)) = kept {
        eprintln!("moonship: it is not noted that Moonship opened: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOT: u64 = 1_000;

    fn version(of: &str) -> Version {
        Version::parse(of).unwrap()
    }

    /// Starts one after another, each with how it ends: how each opens.
    fn starts(ends: &[&str]) -> Vec<&'static str> {
        let (mut kept, mut opens) = (None, Vec::new());
        for (n, end) in ends.iter().enumerate() {
            let this = Opens::next(kept, version("1.2.3"), (7, BOOT + n as u64), BOOT, |_| false).unwrap();
            opens.push(if this.bare() { "bare" } else if this.plain() { "plain" } else { "whole" });
            assert_eq!(this.has_another(), opens[n] != "bare", "one press leads to the last of them: {opens:?}");
            kept = match *end {
                "falls" => Some(this),
                // The computer went down: its next start is a later one.
                "down" => Some(Opens { by: (7, BOOT - 1), ..this }),
                end => this.over(end == "stands"),
            };
            kept = kept.map(|kept| Opens::read(&kept.bytes()).unwrap());
        }
        opens
    }

    #[test]
    fn the_third_start_is_plain_where_two_in_a_row_ended_as_they_opened() {
        assert_eq!(starts(&["falls", "falls", "stands", "stands", "falls"]), ["whole", "whole", "plain", "whole", "whole"]);
        // With everything again it ends again: then one in two stands.
        assert_eq!(starts(&["falls", "falls", "quit", "falls", "stands", "falls", "stands"]), ["whole", "whole", "plain", "whole", "plain", "whole", "plain"]);
        // Two that did not follow on each other, and one that was quit at once
        // or went with the computer, are no reason.
        assert_eq!(starts(&["falls", "stands", "falls", "stands", "falls"]), ["whole"; 5]);
        assert_eq!(starts(&["quit", "quit", "quit", "down", "down", "down", "quit"]), ["whole"; 7]);
        // Nor do they make good what was before.
        assert_eq!(starts(&["falls", "down", "quit", "falls", "quit"]), ["whole", "whole", "whole", "whole", "plain"]);
    }

    #[test]
    fn the_start_after_a_plain_one_that_ended_as_well_is_bare() {
        assert_eq!(starts(&["falls", "falls", "falls", "falls", "stands"]), ["whole", "whole", "plain", "bare", "bare"]);
        // What ends the plain one is there the next day too.
        assert_eq!(starts(&["falls", "falls", "falls", "stands", "falls", "quit", "falls", "down", "falls"]), ["whole", "whole", "plain", "bare", "whole", "bare", "whole", "bare", "bare"]);
        // Until all of it has stood.
        assert_eq!(starts(&["falls", "falls", "falls", "stands", "stands", "falls", "falls", "stands"]), ["whole", "whole", "plain", "bare", "whole", "whole", "whole", "plain"]);
    }

    /// Begins where the disk does as `fall` says, in a process of its own: whether
    /// it is opened again where an error ends it then.
    fn begins_with(fall: &str, again: Option<bool>) {
        crate::alone::alone(|dir| {
            crate::fall::is("test");
            std::fs::write(dir.join("fall"), fall).unwrap();
            assert!(counted().is_some());
            assert_eq!(opens_again(), again);
            // Once it has stood it is as with any other.
            over(true);
            assert_eq!(opens_again(), None);
        });
    }

    #[test]
    fn an_app_that_ends_as_it_opens_is_opened_again_once_that_is_noted() {
        begins_with("", Some(true));
    }

    #[test]
    fn an_app_whose_start_the_disk_did_not_note_is_not_opened_again_and_again() {
        begins_with("test every", Some(false));
    }

    #[test]
    fn another_app_beside_it_is_not_one_that_ended_and_another_version_begins_anew() {
        let kept = Some(Opens { version: version("1.2.3"), falls: 2, plain_fell: true, by: (7, BOOT) });
        assert_eq!(Opens::next(kept, version("1.2.3"), (8, BOOT), BOOT, |by| by == (7, BOOT)), None);
        assert_eq!(Opens::next(kept, version("1.2.4"), (8, BOOT), BOOT, |_| false).unwrap().falls, 0);
        assert_eq!(Opens::next(None, version("1.2.3"), (8, BOOT), BOOT, |_| false).unwrap().falls, 0);
        for odd in ["", "{}", "{\"version\":\"1.2\"}", "\u{0}"] {
            assert_eq!(Opens::read(odd.as_bytes()), None, "{odd:?}");
        }
    }
}
