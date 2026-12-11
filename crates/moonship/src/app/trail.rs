//! The Terminals keys went to, in turn, for Navigate Back and Forward:
//! Rex's ⌥⌘[ and ⌥⌘], which go back to the Pane looked at before, in any
//! Tab or Split, as a browser goes back a page.

use std::collections::HashSet;

/// How many steps the trail keeps: the oldest go first.
const KEPT: usize = 1000;

#[derive(Debug, Default)]
pub struct Trail {
    /// The Terminals keys went to, oldest first; never one twice running.
    visited: Vec<u32>,
    /// Where Navigate Back and Forward stand in it.
    at: usize,
}

impl Trail {
    /// Keys went to `id`. Unless the trail stands there already, that is a
    /// step of its own: what Navigate Back left ahead goes, as the pages
    /// ahead do once a browser opens another.
    pub fn visit(&mut self, id: u32) {
        if self.visited.get(self.at) == Some(&id) {
            return;
        }
        self.visited.truncate(self.at + 1);
        self.visited.push(id);
        if self.visited.len() > KEPT {
            self.visited.remove(0);
        }
        self.at = self.visited.len() - 1;
    }

    /// Only the Terminals `open` holds are still there: the others leave
    /// the trail, and a Terminal it then holds twice running, once. The
    /// trail stands where it stood, or else on the step before.
    pub fn keep(&mut self, open: &[u32]) {
        let open: HashSet<u32> = open.iter().copied().collect();
        if self.visited.iter().all(|id| open.contains(id)) {
            return;
        }
        let mut kept: Vec<u32> = Vec::with_capacity(self.visited.len());
        let mut at = 0;
        for (i, &id) in self.visited.iter().enumerate() {
            if open.contains(&id) && kept.last() != Some(&id) {
                kept.push(id);
            }
            if i <= self.at && !kept.is_empty() {
                at = kept.len() - 1;
            }
        }
        self.visited = kept;
        self.at = at;
    }

    /// The Terminal a step back (`by` -1) or forward (1), where the trail
    /// then stands; none at either end.
    pub fn step(&mut self, by: isize) -> Option<u32> {
        let at = self.at.checked_add_signed(by)?;
        let &id = self.visited.get(at)?;
        self.at = at;
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn walked(ids: &[u32]) -> Trail {
        let mut trail = Trail::default();
        for &id in ids {
            trail.visit(id);
        }
        trail
    }

    #[test]
    fn back_and_forward_retrace_the_steps_and_stop_at_either_end() {
        let mut trail = walked(&[1, 2, 3]);
        assert_eq!(trail.step(1), None);
        assert_eq!(trail.step(-1), Some(2));
        assert_eq!(trail.step(-1), Some(1));
        assert_eq!(trail.step(-1), None);
        assert_eq!(trail.step(1), Some(2));
        assert_eq!(trail.step(1), Some(3));
        assert_eq!(trail.step(1), None);
    }

    #[test]
    fn a_step_of_its_own_drops_what_was_ahead_and_going_where_it_stands_is_none() {
        let mut trail = walked(&[1, 2, 3]);
        assert_eq!(trail.step(-1), Some(2));
        // Keys going where Navigate Back took them make no step.
        trail.visit(2);
        assert_eq!(trail.step(1), Some(3));
        assert_eq!(trail.step(-1), Some(2));
        trail.visit(4);
        assert_eq!(trail.step(1), None);
        assert_eq!(trail.step(-1), Some(2));
        assert_eq!(trail.step(-1), Some(1));
        assert_eq!(trail.step(-1), None);
    }

    #[test]
    fn a_terminal_closed_leaves_the_trail_and_where_it_stood_falls_back_a_step() {
        let mut trail = walked(&[1, 2, 1, 3, 4]);
        assert_eq!(trail.step(-1), Some(3));
        // 2 closes: 1 and 1 meet, and are one step.
        trail.keep(&[1, 3, 4]);
        assert_eq!(trail.step(-1), Some(1));
        assert_eq!(trail.step(-1), None);
        assert_eq!(trail.step(1), Some(3));
        // 3 closes where the trail stands: it stands on the step before.
        trail.keep(&[1, 4]);
        assert_eq!(trail.step(1), Some(4));
        assert_eq!(trail.step(-1), Some(1));
        assert_eq!(trail.step(-1), None);
        // Everything before it closed: it stands on what is left.
        let mut trail = walked(&[1, 2]);
        assert_eq!(trail.step(-1), Some(1));
        trail.keep(&[2]);
        assert_eq!(trail.step(-1), None);
        assert_eq!(trail.step(1), None);
        trail.visit(2);
        assert_eq!(trail.step(-1), None);
        // Everything closed.
        trail.keep(&[]);
        assert_eq!(trail.step(-1), None);
        assert_eq!(trail.step(1), None);
        trail.visit(5);
        assert_eq!(trail.step(-1), None);
    }

    #[test]
    fn the_trail_keeps_its_newest_thousand_steps() {
        let mut trail = walked(&(0..1500).map(|i| i % 2 + u32::from(i >= 1000) * 2).collect::<Vec<_>>());
        let mut back = 0;
        while trail.step(-1).is_some() {
            back += 1;
        }
        assert_eq!(back, KEPT - 1);
    }
}
