//! What rings, as Settings › Notifications shows it: the kinds of
//! notification and the ways each rings (a sound, a banner of the system,
//! the Dock's number), the quiet hours as typed, and the days after which a
//! row left alone is marked Done. The rows themselves are the Settings
//! page's, written to the settings file as every setting is.
use crate::notifications::{Kind, NAMES, Ways, clock};

/// The kinds, as the rows name them, in their three groups (0.31): an
/// agent's, a plan's, then pull requests' and tasks'.
pub const RINGS: [(Kind, &str); 8] = [
    (Kind::Done, "An agent finished"),
    (Kind::Asks, "An agent asks you"),
    (Kind::Failed, "An agent stopped with an error"),
    (Kind::Limit, "A limit ran out"),
    (Kind::Renewed, "A limit renewed"),
    (Kind::Resets, "A banked reset is about to end"),
    (Kind::Checks, "Checks of a pull request"),
    (Kind::Tasks, "A scheduled task ran"),
];

/// The ways each rings, as their columns are headed, in the owner's order
/// (0.31): whether it enters the list at all first. Linux has no Dock: the
/// number stands in the window's title there.
pub const WAYS: [(Ways, &str); 4] = [(Ways::APP, "In App"), (Ways::SYSTEM, "Banner"), (Ways::SOUND, "Sound"), (Ways::DOCK, if cfg!(target_os = "linux") { "Count" } else { "Dock" })];

/// The days after which a finished row left alone is marked Done: never,
/// or so many.
pub const AFTER: [Option<u16>; 5] = [None, Some(3), Some(7), Some(14), Some(30)];

/// The setting of a kind's ways, as the file names it.
pub fn ring_name(kind: Kind) -> &'static str {
    NAMES.iter().find(|name| name.strip_prefix("ring-") == Some(kind.word())).copied().unwrap_or("ring-done")
}

/// What a quiet-hours setting says as typed: `22:00-08:00`, empty for none.
pub fn quiet_words(quiet: Option<(u16, u16)>) -> String {
    quiet.map_or(String::new(), |(from, to)| format!("{}-{}", clock(from), clock(to)))
}

/// Days untouched, as the menu says them.
pub fn after_words(days: Option<u16>) -> String {
    days.map_or("Never".into(), |days| format!("After {days} days"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_its_setting_and_the_settings_take_what_the_rows_write() {
        for (kind, _) in RINGS {
            let name = ring_name(kind);
            assert_eq!(name.strip_prefix("ring-"), Some(kind.word()));
            let mut rings = crate::notifications::Rings::default();
            for (way, _) in WAYS {
                assert!(rings.set(name, &Ways::APP.with(way, true).words()).is_ok());
                assert!(rings.ways(kind).has(way));
            }
            // Not In App: kept so, its other ticks too, and it rings in no way.
            assert!(rings.set(name, &Ways::SOUND.words()).is_ok());
            assert!(!rings.ways(kind).has(Ways::APP) && rings.ways(kind).has(Ways::SOUND) && rings.ways(kind).rung() == Ways::default());
        }
        let mut rings = crate::notifications::Rings::default();
        assert!(rings.set("quiet-hours", "22:00-08:00").is_ok());
        assert_eq!(quiet_words(rings.quiet), "22:00-08:00");
        for days in AFTER {
            assert!(rings.set("done-after", &days.map_or("off".into(), |days| days.to_string())).is_ok());
            assert_eq!(rings.done_after, days);
        }
    }
}
