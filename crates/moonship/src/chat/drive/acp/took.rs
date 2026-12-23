//! How long an agent's steps take. ACP tells no times: they are measured
//! here, from when a call runs, not while it waits for a person's yes.

use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Default)]
pub struct Took {
    /// Since when each call that is under way runs, and whether the agent
    /// said that it does.
    since: HashMap<String, (Instant, bool)>,
}

impl Took {
    /// The agent told of its call `id`, and how far that is by `status`: how
    /// long it took, once it is over.
    pub fn told(&mut self, id: &str, status: Option<&str>, now: Instant) -> Option<f64> {
        if matches!(status, Some("completed" | "failed")) {
            return self.since.remove(id).map(|(since, _)| now.saturating_duration_since(since).as_millis() as f64);
        }
        let runs = status == Some("in_progress");
        let call = self.since.entry(id.to_owned()).or_insert((now, false));
        if runs && !call.1 {
            *call = (now, true);
        }
        None
    }

    /// A person allowed it: it runs from now on.
    pub fn allowed(&mut self, id: &str, now: Instant) {
        if let Some(call) = self.since.get_mut(id) {
            call.0 = now;
        }
    }

    pub fn forget(&mut self) {
        self.since.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_call_is_timed_from_when_it_runs_and_not_while_it_waits_for_a_yes() {
        let (mut took, start) = (Took::default(), Instant::now());
        let at = |s: u64| start + Duration::from_secs(s);
        assert_eq!(took.told("a", Some("pending"), at(0)), None);
        assert_eq!(took.told("a", Some("in_progress"), at(3)), None);
        assert_eq!(took.told("a", Some("in_progress"), at(5)), None);
        assert_eq!(took.told("a", Some("completed"), at(10)), Some(7000.0));
        // It asked first, and the agent said nothing of when it went on.
        took.told("b", None, at(10));
        took.allowed("b", at(40));
        assert_eq!(took.told("b", Some("failed"), at(42)), Some(2000.0));
        // Told only once it was over.
        assert_eq!(took.told("c", Some("completed"), at(43)), None);
        took.allowed("d", at(44));
        assert_eq!(took.told("d", Some("completed"), at(45)), None);
    }
}
