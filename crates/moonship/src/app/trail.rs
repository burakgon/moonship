//! The places keys went to, in turn, for Navigate Back and Forward:
//! Rex's ⌥⌘[ and ⌥⌘], which go back to the Pane looked at before, in any
//! Tab or Split, as a browser goes back a page.

/// How many steps the trail keeps: the oldest go first.
const KEPT: usize = 1000;

#[derive(Debug, Default)]
pub struct Trail<T = u32> {
    /// The places keys went to, oldest first; never one twice running.
    visited: Vec<T>,
    /// Where Navigate Back and Forward stand in it.
    at: usize,
}

impl<T: Eq + Copy> Trail<T> {
    /// Keys went to `id`. Unless the trail stands there already, that is a
    /// step of its own: what Navigate Back left ahead goes, as the pages
    /// ahead do once a browser opens another.
    pub fn visit(&mut self, id: T) {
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

    /// Drop closed tabs and coalesce adjacent visits. If the current
    /// one disappeared, prefer the previous visit.
    pub fn retain(&mut self, mut open: impl FnMut(T) -> bool) {
        let mut n = 0;
        let mut cursor = 0;
        for i in 0..self.visited.len() {
            let item = self.visited[i];
            if open(item) && (n == 0 || self.visited[n - 1] != item) {
                self.visited[n] = item;
                n += 1;
            }
            if i <= self.at {
                cursor = n.saturating_sub(1);
            }
        }
        self.visited.truncate(n);
        self.at = cursor;
    }

    /// Takes out the visits that go to another window.
    pub fn part(&mut self, goes: impl Fn(T) -> bool) -> Vec<T> {
        let part = self.visited.iter().copied().filter(|&id| goes(id)).collect();
        self.retain(|id| !goes(id));
        part
    }

    /// Puts those of another window before all of this one's: a step back
    /// goes to what was looked at here first.
    pub fn join(&mut self, mut part: Vec<T>) {
        part.drain(..part.len().saturating_sub(KEPT.saturating_sub(self.visited.len())));
        self.at = if self.visited.is_empty() { part.len().saturating_sub(1) } else { self.at + part.len() };
        self.visited.splice(0..0, part);
        self.retain(|_| true);
    }

    pub fn recent(&self, mut matches: impl FnMut(T) -> bool) -> Option<T> {
        let seen = self.visited.get(..=self.at)?;
        seen.iter().rev().copied().find(|&t| matches(t))
    }

    /// The place a step back (`by` -1) or forward (1), where the trail
    /// then stands; none at either end.
    pub fn step(&mut self, by: isize) -> Option<T> {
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

    /// What went to another window is no step here, and comes back before all
    /// that was looked at since.
    #[test]
    fn the_steps_of_what_goes_to_another_window_go_along_and_come_back_before_the_others() {
        let mut trail = walked(&[1, 8, 2, 9, 8, 3]);
        assert_eq!(trail.step(-1), Some(8));
        assert_eq!(trail.part(|id| id > 5), [8, 9, 8]);
        assert_eq!((trail.recent(|_| true), trail.step(1)), (Some(2), Some(3)));
        let mut other = Trail::default();
        other.join(vec![8, 9, 8]);
        assert_eq!((other.recent(|_| true), other.step(1), other.step(-1)), (Some(8), None, Some(9)));
        trail.join(other.part(|_| true));
        assert_eq!((trail.recent(|_| true), other.recent(|_| true)), (Some(3), None));
        assert_eq!([(); 6].map(|()| trail.step(-1)), [Some(2), Some(1), Some(8), Some(9), Some(8), None]);
        // No more are kept than before.
        trail.join((0..3000).collect());
        assert_eq!((trail.visited.len(), trail.recent(|_| true)), (KEPT, Some(8)));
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
        trail.retain(|id| [1, 3, 4].contains(&id));
        assert_eq!(trail.step(-1), Some(1));
        assert_eq!(trail.step(-1), None);
        assert_eq!(trail.step(1), Some(3));
        // 3 closes where the trail stands: it stands on the step before.
        trail.retain(|id| [1, 4].contains(&id));
        assert_eq!(trail.step(1), Some(4));
        assert_eq!(trail.step(-1), Some(1));
        assert_eq!(trail.step(-1), None);
        // Everything before it closed: it stands on what is left.
        let mut trail = walked(&[1, 2]);
        assert_eq!(trail.step(-1), Some(1));
        trail.retain(|id| [2].contains(&id));
        assert_eq!(trail.step(-1), None);
        assert_eq!(trail.step(1), None);
        trail.visit(2);
        assert_eq!(trail.step(-1), None);
        // Everything closed.
        trail.retain(|id| [].contains(&id));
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
