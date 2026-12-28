//! The later wakes of a window that are on their way. Whoever waits for a
//! moment asks for it again at each wake that comes before: were each of those
//! a timer of its own, two who wait would double them at every wake.
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How much later than asked one may come, for another to be the same.
const NEAR: Duration = Duration::from_millis(4);

/// No timer runs longer: who waits asks again.
const LONGEST: Duration = Duration::from_secs(30 * 24 * 3600);

/// Each by its waker's `since` and when it comes.
#[derive(Debug, Default)]
pub struct Later(Mutex<Vec<(usize, Instant)>>);

impl Later {
    fn all(&self) -> MutexGuard<'_, Vec<(usize, Instant)>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How long the timer is to run for a wake `delay` from `now`, and when it
    /// comes, which [`Later::came`] is told; none where one on its way comes
    /// at that moment, for all the windows this is for.
    pub fn asks(&self, since: usize, delay: Duration, now: Instant) -> Option<(Duration, Instant)> {
        let mut all = self.all();
        let delay = delay.min(LONGEST);
        let due = now + delay;
        if all.iter().any(|(of, at)| *of <= since && *at >= due && *at - due <= NEAR) {
            return None;
        }
        // In the middle: the same moment is reckoned a little earlier or later
        // by who asks again.
        let delay = delay + NEAR / 2;
        all.push((since, now + delay));
        Some((delay, now + delay))
    }

    /// It came: who asks from here on gets another.
    pub fn came(&self, since: usize, at: Instant) {
        let mut all = self.all();
        if let Some(k) = all.iter().position(|one| *one == (since, at)) {
            all.swap_remove(k);
        }
    }
}

#[cfg(test)]
#[test]
fn those_who_ask_again_at_each_wake_for_the_same_moments_have_one_timer_each() {
    let ms = Duration::from_millis;
    let (later, now) = (Later::default(), Instant::now());
    // Two wait, and each wake in between has both ask again.
    let first = later.asks(0, ms(300), now).unwrap();
    let second = later.asks(0, ms(700), now).unwrap();
    for at in [10, 20, 299] {
        assert_eq!(later.asks(0, ms(300 - at) + Duration::from_micros(300), now + ms(at)), None);
        assert_eq!(later.asks(0, ms(700 - at), now + ms(at)), None);
    }
    // None comes before its moment, nor stands for one that is later than it.
    assert!(first.1 >= now + ms(300) && second.1 >= now + ms(700));
    assert!(later.asks(0, ms(320), now).is_some());
    // A waker made before the window handed its wakes on is for more windows.
    assert!(later.asks(0, ms(900), now).is_some() && later.asks(1, ms(900), now).is_none());
    assert!(later.asks(2, ms(1100), now).is_some() && later.asks(1, ms(1100), now).is_some());
    later.came(0, first.1);
    assert!(later.asks(0, ms(300), now).is_some());
}
