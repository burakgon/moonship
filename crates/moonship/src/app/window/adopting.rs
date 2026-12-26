//! A window that goes on as a newer Moonship by itself (ADR-0076). That one
//! was put on this computer because a person asked for it from elsewhere, as
//! from their phone, and nobody may be here to press Restart: so the window
//! does it once nothing is lost by it and nobody has used one for a while.
//! Until then the button stays, and who asked is told that it waits.
use super::*;
use crate::update::Version;
use crate::updates::{self, Kind, State};

/// How long no window was used before it goes by itself.
const UNUSED: Duration = Duration::from_secs(60);
/// How often it looks again whether it can.
const LOOKS_EVERY: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Adopts {
    /// The updates of this computer as they were told last, and what they
    /// have of a newer Moonship: its number, its version, and whether it is
    /// told that a window waits.
    heard: String,
    entry: Option<(u32, Version, bool)>,
    looked: Option<Instant>,
}

impl Adopts {
    /// Whether it begins anew for that, and not because somebody here
    /// pressed Restart last.
    pub(super) fn waited(&self) -> bool {
        self.entry.is_some()
    }
}

/// The one of `told` that says that Moonship is another version here now
/// than `current`, or that a window of `current` still waits to be it.
fn of(told: &str, current: Version) -> Option<(u32, Version, bool)> {
    updates::read(told).into_iter().filter(|entry| entry.kind == Kind::Moonship && entry.on.is_empty() && entry.state == State::Done).find_map(|entry| {
        let to = Version::parse(&entry.to)?;
        (to > current || to == current && entry.window).then_some((entry.id, to, entry.window))
    })
}

impl Viewer {
    /// Has this program begin anew as the newer Moonship, where a person had
    /// that brought here from elsewhere.
    pub(super) fn adopt(&mut self, view: View) {
        if !self.main() || self.relaunched.is_some() {
            return;
        }
        let Some(updater) = &self.updater else { return };
        let told = self.local_bar().map_or("", |(_, bar)| bar.updates());
        if self.adopts.heard != told {
            let entry = of(told, Version::current());
            (self.adopts.heard, self.adopts.entry, self.adopts.looked) = (told.to_owned(), entry, None);
        }
        let Some((id, version, waits)) = self.adopts.entry else { return };
        // This is the one that was waited for.
        if version == Version::current() {
            self.adopts.entry = None;
            return self.tell_adopting(id, false);
        }
        if self.adopts.looked.is_some_and(|looked| looked.elapsed() < LOOKS_EVERY) {
            return;
        }
        let stage = updater.stage();
        let stake = self.all_at_stake(view);
        let lost = stake.waits || stake.asks || stake.making || stake.leaving.is_some() || stake.documents || !stake.pages.is_empty();
        let used = !windows::unused(if self.control { Duration::ZERO } else { UNUSED });
        match stage {
            Stage::Installing(_) | Stage::Installed(_) => return,
            Stage::Replaced(version) if !lost && !used => return updater.restart(version),
            // It looks at what lies here now; until then it is no window's
            // to restart.
            Stage::Replaced(_) => {}
            _ => updater.inspect(),
        }
        self.adopts.looked = Some(Instant::now());
        view.waker().wake_after(LOOKS_EVERY + Duration::from_millis(100));
        if matches!(stage, Stage::Replaced(_)) && !waits {
            self.adopts.entry = Some((id, version, true));
            self.tell_adopting(id, true);
        }
    }

    /// Tells the Core, for whoever asked, whether a window waits here.
    fn tell_adopting(&self, id: u32, waits: bool) {
        let Some((connection, _)) = self.local_bar() else { return };
        let (connection, words) = (connection.clone(), ["window".to_owned(), id.to_string(), if waits { "waits" } else { "" }.to_owned()]);
        std::thread::spawn(move || drop(connection.updates(&words)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::Entry;

    #[test]
    fn a_window_goes_on_only_as_a_newer_moonship_that_was_brought_here() {
        let entry = |to: &str| Entry { id: 7, kind: Kind::Moonship, profile: updates::own::NAME.into(), title: "Moonship".into(), to: to.into(), state: State::Done, ..Entry::default() };
        let says = |entry: Entry| of(&updates::told(&[entry]), Version::parse("0.47.0").unwrap());
        assert_eq!(says(entry("0.48.0")), Some((7, Version::parse("0.48.0").unwrap(), false)));
        assert_eq!(says(Entry { window: true, ..entry("0.48.0") }).map(|(.., waits)| waits), Some(true));
        // The window that waited is that one now, and says so once.
        assert!(says(entry("0.47.0")).is_none() && says(Entry { window: true, ..entry("0.47.0") }).is_some());
        // Of another computer, not done yet, or of an agent.
        for other in [Entry { on: "studio".into(), ..entry("0.48.0") }, Entry { state: State::Runs, ..entry("0.48.0") }, Entry { kind: Kind::Update, ..entry("0.48.0") }] {
            assert_eq!(says(other), None);
        }
    }
}
