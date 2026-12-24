//! What a chat's agent has of the person's MCP servers. Their list may change
//! while the chat goes on: it is looked at before a message, and nothing of
//! it is read again while its file is the same.
//!
//! Some agents do nothing else until every server has answered, and one that
//! hangs never does. Whoever waits for that, with a message or at a panel,
//! waits five seconds and once: the agent begins again without them then, and
//! has them in the quiet after a turn, when nobody waits. Who comes before
//! they are there does not wait for them a second time.

use crate::chat::js::J;
use crate::mcp_list::given::{self, Stamp};
use std::time::Duration;

/// How long a message waits for them, at most.
pub const WAIT: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct Servers {
    /// What the agent was given, in its own form of it; null for none.
    given: J,
    /// Whether it answered since then.
    came: bool,
    /// What it would be given now, and how the list was as that was found.
    now: J,
    seen: Option<Stamp>,
    /// How often it was given them in vain, for somebody waited.
    vain: u8,
    /// Those that never answered it, and how the list was then: it is given
    /// them no more while that is the same.
    silent: Vec<String>,
    silent_in: Stamp,
}

impl Servers {
    /// Whether the agent would be given others now, as `look` finds them.
    pub fn changed(&mut self, look: impl FnOnce() -> J) -> bool {
        let stamp = given::stamp();
        if self.seen.as_ref() != Some(&stamp) {
            if self.silent_in != stamp {
                self.silent.clear();
            }
            self.seen = Some(stamp);
            let mut now = look();
            if let J::Obj(servers) = &mut now {
                servers.retain(|(name, _)| !self.silent.contains(name));
            }
            if now == J::obj() {
                now = J::Null;
            }
            if now != self.now {
                self.now = now;
                self.vain = 0;
            }
        }
        self.now != self.given
    }

    /// What it is given now.
    pub fn give(&mut self) -> &J {
        self.came = false;
        self.given = self.now.clone();
        &self.given
    }

    /// What it has of them, in its own form; null for none.
    pub fn given(&self) -> &J {
        &self.given
    }

    pub fn has_any(&self) -> bool {
        self.given != J::Null
    }

    /// Whether somebody waits for them: not once more after a time in vain,
    /// until the list says something else.
    pub fn are_waited_for(&self) -> bool {
        self.vain == 0
    }

    /// After how much quiet it is given them once more, while nobody waits.
    pub fn come_after(&self) -> Option<Duration> {
        match self.vain {
            1 => Some(Duration::from_secs(1)),
            2 => Some(Duration::from_secs(30)),
            _ => None,
        }
    }

    /// It has them, after `took`. Those it names as `silent` it is given no
    /// more.
    pub fn came(&mut self, took: Duration, silent: Vec<String>) {
        if took <= WAIT || !silent.is_empty() {
            self.vain = 0;
        }
        self.came = true;
        self.silent.extend(silent);
        self.silent_in = self.seen.flatten();
    }

    pub fn silent(&self) -> &[String] {
        &self.silent
    }

    /// Somebody waited too long for them, or waits already: the agent begins
    /// again without them.
    pub fn in_vain(&mut self) {
        self.none_yet();
        self.vain = self.vain.saturating_add(1);
    }

    /// It takes none of these.
    pub fn refused(&mut self) {
        self.none_yet();
        self.vain = u8::MAX;
    }

    /// Whether it goes on without them, for they came in vain.
    pub fn stay_away(&self) -> bool {
        self.vain > 0 && !self.came
    }

    /// Another run of the agent has none yet.
    pub fn none_yet(&mut self) {
        (self.given, self.came, self.seen) = (J::Null, false, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn somebody_waits_for_them_once_and_they_come_in_the_quiet() {
        let list = |names: &[&str]| names.iter().fold(J::obj(), |all, name| all.with(name, 1u64));
        let mut servers = Servers::default();
        assert!(servers.changed(|| list(&["a", "b"])) && servers.are_waited_for() && !servers.stay_away());
        assert_eq!(servers.give(), &list(&["a", "b"]));
        // The list's file is the same: it is not read again.
        assert!(!servers.changed(|| unreachable!()));
        servers.in_vain();
        assert!(servers.changed(|| list(&["a", "b"])) && !servers.are_waited_for() && servers.stay_away());
        let first = servers.come_after().unwrap();
        // They came then, and are late at each start: nobody waits for them.
        servers.give();
        assert!(servers.stay_away());
        servers.came(WAIT * 2, vec![]);
        assert!(!servers.stay_away());
        servers.none_yet();
        assert!(servers.changed(|| list(&["a", "b"])) && !servers.are_waited_for());
        servers.in_vain();
        assert!(servers.come_after().unwrap() > first);
        servers.in_vain();
        assert_eq!(servers.come_after(), None);
        // In time they are waited for again, and so is another list.
        servers.came(WAIT / 2, vec![]);
        assert!(servers.are_waited_for());
        servers.refused();
        assert!(!servers.are_waited_for() && servers.come_after().is_none());
        servers.none_yet();
        assert!(servers.changed(|| list(&["a", "c"])) && servers.are_waited_for());
        // One that never answers is in none that it is given from then on.
        servers.give();
        servers.came(WAIT * 6, vec!["c".into()]);
        servers.none_yet();
        assert!(servers.changed(|| list(&["a", "c"])) && servers.are_waited_for());
        assert_eq!((servers.give().clone(), servers.silent()), (list(&["a"]), &["c".to_owned()][..]));
        servers.came(WAIT, vec!["a".into()]);
        servers.none_yet();
        assert!(!servers.changed(|| list(&["a", "c"])) && !servers.has_any());
    }
}
