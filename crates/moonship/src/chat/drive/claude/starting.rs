//! What a start of Claude Code waits for, where that takes a while (0.54):
//! the servers of tools it is given, and the hooks that run as a session
//! begins. It does not say which one is slow, so all of them are named.

use super::{Claude, Event};
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// So long a start may take before it is said what it waits for.
const SLOW: Duration = Duration::from_secs(3);

#[derive(Debug, Default)]
pub(super) struct Starting {
    servers: Vec<String>,
    /// Those that run, by their ids.
    hooks: Vec<(String, String)>,
    since: Option<Instant>,
    /// The chat was told of it.
    told: bool,
}

impl Starting {
    fn changed(&mut self, was_waiting: bool) {
        let waits = !(self.servers.is_empty() && self.hooks.is_empty());
        if !waits {
            self.since = None;
        } else if !was_waiting {
            self.since = Some(Instant::now());
        }
    }

    fn waits(&self) -> bool {
        !(self.servers.is_empty() && self.hooks.is_empty())
    }
}

impl Claude {
    /// It is given these servers, and reads nothing until they have answered;
    /// none as they did.
    pub(super) fn starts_with(&mut self, servers: &J) {
        let waited = self.starting.waits();
        self.starting.servers = servers.members().iter().map(|(name, _)| name.clone()).collect();
        self.starting.changed(waited);
        self.starts_said();
    }

    /// Nothing of a start goes on any more.
    pub(super) fn starts_no_more(&mut self) {
        (self.starting.servers, self.starting.hooks, self.starting.since) = Default::default();
        self.starts_said();
    }

    /// A hook of a beginning session runs, or is over.
    pub(super) fn starts_hook(&mut self, frame: &J, runs: bool) {
        let waited = self.starting.waits();
        let id = frame.str("hook_id").unwrap_or_default();
        if !runs {
            self.starting.hooks.retain(|(known, _)| known != id);
        } else if matches!(frame.str("hook_event"), Some("SessionStart" | "Setup")) {
            let name = frame.str("hook_name").filter(|name| !name.is_empty()).or_else(|| frame.str("hook_event")).unwrap_or_default();
            self.starting.hooks.push((id.to_owned(), name.to_owned()));
        }
        self.starting.changed(waited);
        self.starts_said();
    }

    /// Told anew where the chat shows it, and taken back once it is over.
    fn starts_said(&mut self) {
        if !self.starting.told {
            return;
        }
        self.starting.told = self.starting.waits();
        let told = if self.starting.told { self.starts() } else { J::Null };
        self.events.push(Event::State(J::obj().with("starts", told)));
    }

    fn starts(&self) -> J {
        let names = |names: Vec<&String>| J::Arr(names.into_iter().map(|name| J::from(name.as_str())).collect());
        let mut hooks: Vec<&String> = self.starting.hooks.iter().map(|(_, name)| name).collect();
        hooks.dedup();
        J::obj().with("servers", names(self.starting.servers.iter().collect())).with("hooks", names(hooks))
    }

    pub(super) fn starts_wake(&self) -> Option<Instant> {
        self.starting.since.filter(|_| !self.starting.told && self.process.is_some()).map(|since| since + SLOW)
    }

    pub(super) fn starts_tick(&mut self, now: Instant) {
        if self.starts_wake().is_some_and(|at| now >= at) {
            self.starting.told = true;
            self.starts_said();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_of_the_start_is_waited_for_until_it_is_over() {
        let mut claude = Claude::new("c1", "/tmp", "s1", None, None, None);
        let hook = |event: &str| J::obj().with("hook_id", "h1").with("hook_name", format!("{event}:startup")).with("hook_event", event);
        claude.starts_hook(&hook("PreToolUse"), true);
        assert!(!claude.starting.waits());
        claude.starts_hook(&hook("SessionStart"), true);
        claude.starts_with(&J::obj().with("github", J::obj()).with("files", J::obj()));
        assert_eq!(claude.starts().text(), r#"{"servers":["github","files"],"hooks":["SessionStart:startup"]}"#);
        claude.starting.told = true;
        claude.starts_with(&J::Null);
        assert!(claude.starting.waits());
        claude.starts_hook(&hook("SessionStart"), false);
        assert!(!claude.starting.waits() && !claude.starting.told);
        assert!(matches!(claude.events.last(), Some(Event::State(told)) if told.get("starts") == Some(&J::Null)));
    }
}
