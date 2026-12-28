//! An answer that never comes (0.53). A request may hang without an end: its
//! connection stays open and nothing is said over it, and the agent waits
//! for ever. Nothing tells a long thought from that, so no turn is ended for it;
//! the chat says how long nothing came, and its Stop stands beside that.
use std::time::{Duration, Instant};

/// How long nothing comes before it is said, and what it is said in.
const LONG: Duration = Duration::from_secs(600);

/// Where nothing came since `since`: how long that is, in words.
pub(super) fn says(since: Instant, now: Instant) -> Option<String> {
    let times = now.saturating_duration_since(since).as_secs() / LONG.as_secs();
    (times > 0).then(|| format!("No answer for {} minutes", times * LONG.as_secs() / 60))
}

/// When that is looked at next.
pub(super) fn wake(since: Instant, now: Instant) -> Instant {
    let times = now.saturating_duration_since(since).as_secs() / LONG.as_secs();
    since + LONG * (times as u32 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_nothing_came_is_said_in_tens_of_minutes() {
        let since = Instant::now();
        let after = |seconds: u64| since + Duration::from_secs(seconds);
        assert_eq!(says(since, after(599)), None);
        assert_eq!(says(since, after(600)).unwrap(), "No answer for 10 minutes");
        assert_eq!(says(since, after(1799)).unwrap(), "No answer for 20 minutes");
        assert_eq!((wake(since, after(5)), wake(since, after(601))), (after(600), after(1200)));
    }
}
