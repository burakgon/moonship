//! When a link that is away is tried again. One that a person wants never
//! gives up: quick at first, then slower, and once that computer refused it a
//! few times in ten minutes at most, as a server counts who is refused and
//! shuts them out for a while. Only where another computer may have answered
//! does it wait for a person.
use std::time::{Duration, Instant};

/// What another try can come to, by why the last one failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// Nobody answered, or the way there broke.
    Away,
    /// It answered, and let nobody in or has not what is asked for there.
    Refused,
    /// What answered has another key or another Moonship than the one that is
    /// known here. Whether it is the same computer a person has to say.
    Another,
}

impl Why {
    /// `reason` is what ssh and the Bridge said, as it stands in the row.
    pub fn read(reason: &str) -> Self {
        // Its own words for that are no word of the other computer's.
        let has = |words: &[&str]| !reason.contains(super::KEPT) && words.iter().any(|word| reason.contains(word));
        if has(&["device identity changed", "REMOTE HOST IDENTIFICATION HAS CHANGED", "Host key verification failed"]) {
            Self::Another
        } else if has(&[
            "Permission denied",
            "Too many authentication failures",
            "no matching host key type",
            "SSH identity file unavailable",
            "moonship: not found on ",
            "incompatible bridge",
        ]) {
            Self::Refused
        } else {
            Self::Away
        }
    }
}

const FIRST: Duration = Duration::from_millis(100);
const MINUTE: Duration = Duration::from_secs(60);
/// How long one that was refused waits, the first times and from then on.
const REFUSED: [Duration; 3] = [Duration::from_secs(120), Duration::from_secs(300), Duration::from_secs(600)];
/// In so long so many refusals at most, whatever else would have it tried.
const COUNTED: (Duration, usize) = (Duration::from_secs(600), 4);
/// Between two changes of the network that have it tried at once.
const RESTS: Duration = Duration::from_secs(5);
/// For tests only: how long one that was refused waits, in milliseconds.
const REFUSED_VAR: &str = "MOONSHIP_LINK_REFUSED_MS";

/// The tries of one link while it is away.
pub(super) struct Pace {
    away: Instant,
    delay: Duration,
    refused: Vec<Instant>,
    hurried: Option<Instant>,
}

impl Pace {
    pub fn new(now: Instant) -> Self {
        Self { away: now, delay: FIRST, refused: Vec::new(), hurried: None }
    }

    /// It was there: quick again. What was refused stays counted.
    pub fn anew(&mut self, now: Instant) {
        (self.away, self.delay) = (now, FIRST);
    }

    /// How long to wait after a try that ended for this.
    pub fn after(&mut self, why: Why, now: Instant) -> Duration {
        if why == Why::Refused {
            self.refused.push(now);
            if let Some(ms) = std::env::var(REFUSED_VAR).ok().and_then(|ms| ms.parse().ok()) {
                return Duration::from_millis(ms);
            }
            return REFUSED[(self.refused.len() - 1).min(REFUSED.len() - 1)];
        }
        // An eighth of the time it is away, once that is much: a computer that
        // is off for the night is not asked every five seconds.
        let most = (now.duration_since(self.away) / 8).clamp(Duration::from_secs(5), MINUTE / 2);
        let delay = self.delay.min(most);
        self.delay = (self.delay * 2).min(MINUTE / 2);
        delay
    }

    /// The network changed, or the computer woke: whether it is tried before
    /// its time, and quickly again from then on. Not over and over, where a
    /// network never rests or that computer refuses it.
    pub fn hurries(&mut self, now: Instant) -> bool {
        let refused = self.refused.iter().filter(|at| now.duration_since(**at) < COUNTED.0).count();
        let may = refused < COUNTED.1 && self.hurried.is_none_or(|at| now.duration_since(at) >= RESTS);
        if may {
            self.anew(now);
            self.hurried = Some(now);
        }
        may
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The seconds at which it is tried, from the first try on that fails at
    /// once, for so long.
    fn tries(why: Why, seconds: u64) -> Vec<f64> {
        let begun = Instant::now();
        let (mut pace, mut at, mut tries) = (Pace::new(begun), begun, vec![]);
        while at < begun + Duration::from_secs(seconds) {
            tries.push(at.duration_since(begun).as_secs_f64());
            at += pace.after(why, at);
        }
        tries
    }

    #[test]
    fn one_that_is_away_is_tried_quickly_at_first_and_every_half_minute_in_the_end() {
        let tries = tries(Why::Away, 3600);
        let first: Vec<f64> = tries.iter().take(8).map(|at| (at * 10.).round() / 10.).collect();
        assert_eq!(first, [0., 0.1, 0.3, 0.7, 1.5, 3.1, 6.3, 11.3]);
        let gaps: Vec<f64> = tries.windows(2).map(|two| two[1] - two[0]).collect();
        assert!(gaps.windows(2).all(|two| two[0] <= two[1] + 1e-6), "{gaps:?}");
        assert!((29.9..30.1).contains(gaps.last().unwrap()), "{gaps:?}");
        // Never six within thirty seconds, once it is slow: some servers shut
        // out who comes as often as that.
        assert!(tries.windows(6).filter(|six| six[0] > 60.).all(|six| six[5] - six[0] > 30.), "{tries:?}");
        // It never gives up.
        assert!(tries.len() > 110, "{}", tries.len());
    }

    #[test]
    fn one_that_was_refused_is_tried_a_few_times_in_ten_minutes_and_not_oftener_when_the_network_changes() {
        let tries = tries(Why::Refused, 3 * 3600);
        for from in &tries {
            let within = tries.iter().filter(|at| (*from..from + 600.).contains(at)).count();
            assert!(within <= 3, "{within} from {from}: {tries:?}");
        }
        assert!(tries.len() > 15, "{tries:?}");
        // A network that comes and goes has it tried a fourth time, no fifth.
        let now = Instant::now();
        let at = |seconds: u64| now + Duration::from_secs(seconds);
        let mut pace = Pace::new(now);
        for seconds in [0, 10, 20, 30] {
            assert!(pace.hurries(at(seconds)));
            pace.after(Why::Refused, at(seconds));
        }
        assert!(!pace.hurries(at(599)));
        assert!(pace.hurries(at(601)));
    }

    #[test]
    fn a_network_that_changes_has_one_that_is_away_tried_quickly_again_and_one_that_never_rests_does_not() {
        let now = Instant::now();
        let at = |seconds: u64| now + Duration::from_secs(seconds);
        let mut pace = Pace::new(now);
        for _ in 0..20 {
            pace.after(Why::Away, at(600));
        }
        assert_eq!(pace.after(Why::Away, at(600)), MINUTE / 2);
        assert!(pace.hurries(at(600)));
        assert_eq!(pace.after(Why::Away, at(600)), FIRST);
        assert!(!pace.hurries(at(603)) && pace.hurries(at(605)));
        // Once it was there it begins anew.
        for _ in 0..20 {
            pace.after(Why::Away, at(900));
        }
        pace.anew(at(900));
        assert_eq!(pace.after(Why::Away, at(900)), FIRST);
    }

    #[test]
    fn only_another_key_or_another_moonship_waits_for_a_person() {
        for (reason, why) in [
            ("Moonship device identity changed. Check the remote computer before pairing again", Why::Another),
            ("SSH ended before the remote Moonship answered. Host key verification failed.", Why::Another),
            ("SSH ended before the remote Moonship answered. dev@studio: Permission denied (publickey).", Why::Refused),
            ("SSH ended before the remote Moonship answered. Received disconnect from 192.0.2.7 port 22:2: Too many authentication failures", Why::Refused),
            ("SSH identity file unavailable", Why::Refused),
            ("SSH ended before the remote Moonship answered. moonship: not found on Linux x86_64", Why::Refused),
            ("SSH ended before the remote Moonship answered. ssh: connect to host studio port 22: Connection refused", Why::Away),
            ("SSH ended before the remote Moonship answered. ssh: Could not resolve hostname studio: nodename nor servname provided, or not known", Why::Away),
            ("SSH ended before the remote Moonship answered. ssh: connect to host studio port 22: No route to host", Why::Away),
            ("SSH handshake timed out", Why::Away),
            ("", Why::Away),
        ] {
            assert_eq!(Why::read(reason), why, "{reason}");
        }
    }
}
