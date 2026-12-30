//! Which of the ways to another side is taken. iroh opens one for each
//! address that leads there, asks here whenever there is a new one, and closes
//! those that were not taken.
//!
//! The quickest is taken, as iroh does by itself. But a way that was just
//! found to lead there is better than one that no longer does, however quick
//! that was: where the other side has gone into another network it says that
//! it left the old one, and what is open goes on in the new one at once.

use iroh::endpoint::transports::{Addr, FourTuple, PathSelection, PathSelectionContext, PathSelector};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::time::Instant;

/// Whoever is quicker by so much is worth going over for, and so is whoever
/// takes half the time: a cable beside Wi-Fi.
const GAINS: Duration = Duration::from_millis(5);
/// What goes through Tailscale is sealed twice. It is taken where nothing
/// else leads there, or much slower.
const TAILSCALE: Duration = Duration::from_millis(5);
/// For so long after the other side left an address the next way that is found
/// is the one to where it is now.
const LEFT: Duration = Duration::from_secs(3);
/// What nobody looks at any more is forgotten.
const FORGETS: Duration = Duration::from_secs(60);

/// How often the other side has left an address of its own, by the way that
/// is taken there.
#[derive(Debug, Default)]
pub struct Choice(Mutex<HashMap<SocketAddr, Seen>>);

#[derive(Debug)]
struct Seen {
    left: u64,
    /// Since when it is this number.
    since: Instant,
    looked: Instant,
}

/// What it costs to go some way: less is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Cost {
    Direct(Duration),
    /// Over a relay it goes where nothing else leads there.
    Relay(Duration),
}

fn cost(way: &FourTuple, takes: Duration) -> Cost {
    match way.remote() {
        Addr::Ip(at) if is_tailscale(at.ip()) => Cost::Direct(takes + TAILSCALE),
        Addr::Ip(_) => Cost::Direct(takes),
        _ => Cost::Relay(takes),
    }
}

fn is_better(new: Cost, taken: Cost) -> bool {
    match (new, taken) {
        (Cost::Direct(new), Cost::Direct(taken)) | (Cost::Relay(new), Cost::Relay(taken)) => new + GAINS <= taken || new * 2 <= taken,
        _ => new < taken,
    }
}

/// 100.64.0.0/10 and fd7a:115c:a1e0::/48, and a door that leads there, which
/// a phone's app opens on the phone itself.
fn is_tailscale(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.octets()[0] == 100 && ip.octets()[1] & 0xc0 == 64 || ip.is_loopback(),
        IpAddr::V6(ip) => ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

fn place(way: &FourTuple) -> Option<SocketAddr> {
    match way.remote() {
        Addr::Ip(at) => Some(at),
        _ => None,
    }
}

impl Choice {
    fn seen(&self) -> MutexGuard<'_, HashMap<SocketAddr, Seen>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes in how often the side at `at` has left an address until now. To
    /// be called once in a while for the way that is taken.
    pub fn saw(&self, at: SocketAddr, left: u64) {
        let now = Instant::now();
        let mut all = self.seen();
        all.retain(|_, seen| now - seen.looked < FORGETS);
        let seen = all.entry(at).or_insert(Seen { left, since: now, looked: now });
        if seen.left != left {
            (seen.left, seen.since) = (left, now);
        }
        seen.looked = now;
    }

    /// Whether the other side has just left an address, by which `at` may
    /// lead nowhere any more.
    fn has_left(&self, at: Option<SocketAddr>, left: u64) -> bool {
        let all = self.seen();
        match at.and_then(|at| all.get(&at)) {
            Some(seen) => left > seen.left || left > 0 && seen.since.elapsed() < LEFT,
            None => left > 0,
        }
    }
}

impl PathSelector for Choice {
    fn select(&self, all: &PathSelectionContext<'_>) -> PathSelection {
        let current = all.current();
        let (mut left, mut taken, mut best) = (0, None::<Cost>, None);
        for way in all.paths() {
            let Some(told) = way.stats() else { continue };
            left += told.frame_rx.remove_address;
            let cost = cost(way.network_path(), told.rtt);
            if Some(way.network_path()) == current {
                taken = Some(taken.map_or(cost, |taken| taken.min(cost)));
            } else if best.as_ref().is_none_or(|(_, best)| cost < *best) {
                best = Some((way, cost));
            }
        }
        let mut choice = PathSelection::none();
        if let Some((way, cost)) = best {
            let is_now = || matches!(cost, Cost::Direct(_)) && self.has_left(current.and_then(place), left);
            if taken.is_none_or(|taken| is_better(cost, taken) || is_now()) {
                choice.set(&way);
            }
        }
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    #[test]
    fn a_quicker_way_is_worth_going_over_for_and_a_little_quicker_one_is_not() {
        let lan = |micros| Cost::Direct(Duration::from_micros(micros));
        assert!(is_better(lan(500), lan(3000)), "a cable beside Wi-Fi");
        assert!(!is_better(lan(3000), lan(500)));
        assert!(!is_better(lan(2000), lan(3000)));
        assert!(!is_better(lan(48_000), lan(52_000)));
        assert!(is_better(lan(30_000), lan(52_000)));
        assert!(is_better(Cost::Direct(ms(90)), Cost::Relay(ms(20))));
        assert!(!is_better(Cost::Relay(ms(20)), Cost::Direct(ms(90))));
    }

    #[test]
    fn in_a_network_of_its_own_it_goes_there_directly_and_not_through_tailscale() {
        let way = |at: &str| FourTuple::from_remote(Addr::Ip(at.parse().unwrap()));
        let through = ["100.101.102.103:47762", "[fd7a:115c:a1e0::5]:47762", "127.0.0.1:50123"].map(|at| cost(&way(at), ms(1)));
        for direct in ["192.168.1.7:47762", "100.10.2.3:47762", "[fd00::7]:47762"] {
            let direct = cost(&way(direct), ms(1));
            for through in through {
                assert!(is_better(direct, through));
                assert!(!is_better(through, direct));
            }
        }
        // Much slower, it is no longer worth it.
        assert!(is_better(through[0], cost(&way("192.0.2.7:47762"), ms(40))));
    }

    #[tokio::test(start_paused = true)]
    async fn the_next_way_after_the_other_side_left_an_address_is_where_it_is_now() {
        let (choice, at) = (Choice::default(), "192.168.1.7:47762".parse().unwrap());
        choice.saw(at, 0);
        assert!(!choice.has_left(Some(at), 0));
        // Before anybody looked again.
        assert!(choice.has_left(Some(at), 1));
        choice.saw(at, 1);
        assert!(choice.has_left(Some(at), 1));
        // It went on there: what was left was another one.
        tokio::time::advance(LEFT).await;
        choice.saw(at, 1);
        assert!(!choice.has_left(Some(at), 1));
        assert!(choice.has_left(Some(at), 2));
        tokio::time::advance(FORGETS).await;
        choice.saw("192.0.2.9:1".parse().unwrap(), 0);
        assert_eq!(choice.seen().len(), 1);
    }
}
