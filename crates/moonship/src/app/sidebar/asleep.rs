//! What the list knows of agents asleep, as each one's Core tells it: which
//! can be put to sleep, which sleep, and since when.
use super::*;
use crate::asleep::{ASLEEP, CAN, NOT_WOKEN, WAKING};

/// How an agent slept before it was asked to wake: its Terminal, one of the
/// states of `asleep`, and what was said with that.
pub type Slept = (u32, u32, String);

impl Bar {
    /// How the agent in a Terminal stands with sleep, one of `asleep::CAN`
    /// and those after it, and what is said with that. None where there is
    /// no such thing: a shell, an agent that cannot be opened again, or a
    /// computer whose Moonship knows no sleep. One that tells no Status has
    /// it as any other.
    pub fn sleep(&self, id: u32) -> Option<(u32, &str)> {
        let facts = self.facts.get(&id).filter(|facts| facts.exited.is_none() && facts.sleep > 0)?;
        Some((facts.sleep, &facts.sleep_says))
    }

    /// Whether the agent in a Terminal is asleep: also as it wakes, until it
    /// has drawn something, and where it did not wake.
    pub fn sleeps(&self, id: u32) -> bool {
        self.sleep(id).is_some_and(|(sleep, _)| matches!(sleep, ASLEEP | WAKING | NOT_WOKEN))
    }

    /// Since when it sleeps, by this computer's clock, as a tip says it.
    pub(super) fn asleep_since(&self, id: u32) -> Option<String> {
        self.sleep(id).filter(|&(sleep, _)| sleep == ASLEEP)?;
        let &(_, since) = self.sidebar.asleep.iter().find(|(terminal, _)| *terminal == id)?;
        Some(format!("Asleep since {}", tidy::until_words(since, crate::core::seconds())))
    }

    /// Whether an agent of this computer can ever be put to sleep.
    pub fn knows_sleep(&self) -> bool {
        self.facts.keys().any(|&id| self.sleep(id).is_some())
    }

    /// The agents that can be put to sleep now, in the order of their
    /// Terminals: in a window of its own those it has.
    pub fn quiet_agents(&self) -> Vec<u32> {
        let here = |id: u32| self.whole() || self.has_here(id) == Some(true);
        let mut quiet: Vec<u32> = self.facts.keys().copied().filter(|&id| here(id) && self.sleep(id).is_some_and(|(sleep, _)| sleep == CAN)).collect();
        quiet.sort_unstable();
        quiet
    }

    /// The agents of a workspace of a computer in the list, by their
    /// Terminals. The row of a project's own folder is its heading, and
    /// stands for all that is under it.
    pub fn agents_of(&self, computer: &str, workspace: &str) -> Vec<u32> {
        let group = self.list.groups.iter().find(|group| group.name == computer);
        let entry = group.and_then(|group| group.rows.iter().find(|entry| entry.workspace == workspace));
        match entry {
            Some(entry) if entry.own && !entry.temp => self.project_agents(computer, &entry.root),
            entry => entry.map(|entry| entry.agents().collect()).unwrap_or_default(),
        }
    }

    /// And those of all workspaces of a project, by its folder.
    pub fn project_agents(&self, computer: &str, root: &str) -> Vec<u32> {
        let rows = self.list.groups.iter().filter(|group| group.name == computer).flat_map(|group| &group.rows);
        rows.filter(|entry| entry.root == root).flat_map(list::Entry::agents).collect()
    }

    /// Shows of agents that they wake, as who asked them to knows it before
    /// their Core says so. How each of them slept comes back, for where it
    /// could not be asked after all.
    pub fn begin_to_wake(&mut self, ids: &[u32]) -> Vec<Slept> {
        let mut slept = Vec::new();
        for id in ids {
            if let Some(facts) = self.facts.get_mut(id).filter(|facts| matches!(facts.sleep, ASLEEP | NOT_WOKEN)) {
                slept.push((*id, std::mem::replace(&mut facts.sleep, WAKING), std::mem::take(&mut facts.sleep_says)));
            }
        }
        slept
    }

    /// They could not be asked, and sleep on as they did.
    pub fn sleep_on(&mut self, slept: Vec<Slept>) {
        for (id, sleep, says) in slept {
            if let Some(facts) = self.facts.get_mut(&id).filter(|facts| facts.sleep == WAKING) {
                (facts.sleep, facts.sleep_says) = (sleep, says);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Claude Code without Moonship's hook tells no Status: it is put to
    /// sleep all the same, or says why it is not.
    #[test]
    fn an_agent_that_tells_no_status_can_be_put_to_sleep_too() {
        use crate::asleep::{NOT_NOW, NOTHING_SAID};
        let mut bar = Bar::new(Default::default());
        let mut told = |id: u32, exited: Option<i32>, sleep: u32, says: &str| {
            bar.facts.insert(id, Facts { id, program: "claude".into(), exited, sleep, sleep_says: says.into(), ..Facts::default() });
        };
        told(1, None, CAN, "");
        told(2, None, NOT_NOW, NOTHING_SAID);
        told(3, Some(0), CAN, "");
        told(4, None, 0, "");
        assert_eq!([1, 2, 3, 4].map(|id| bar.sleep(id)), [Some((CAN, "")), Some((NOT_NOW, NOTHING_SAID)), None, None]);
        assert_eq!((bar.quiet_agents(), bar.knows_sleep(), bar.sleeps(1)), (vec![1], true, false));
    }
}
