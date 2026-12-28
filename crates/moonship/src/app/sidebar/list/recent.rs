//! The conversations of all computers by when they were used last: what a
//! person goes through with a key held, to be back in one of them at once.
use super::*;

/// A conversation as its row in the list says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recent {
    pub computer: String,
    pub terminal: u32,
    pub icon: Icon,
    pub hue: Option<usize>,
    pub name: String,
    /// What its project is called.
    pub project: String,
    pub state: State,
    pub inferred: bool,
}

impl Recent {
    /// Whether it is this one, by its computer and its Terminal.
    pub fn is(&self, one: &(String, u32)) -> bool {
        (self.computer.as_str(), self.terminal) == (one.0.as_str(), one.1)
    }
}

impl Bar {
    /// The conversation the Main area shows, by its own Terminal: that of a
    /// Helper is the one it works for. None where a shell is there.
    pub fn conversation_in_front(&self) -> Option<u32> {
        self.selection().map(|id| self.root(id)).filter(|&id| self.has_terminal(id) && !self.rings(id))
    }

    /// The conversations used last, at most `most` of them: the one in `front`
    /// first, then those the person went to, of which `gone` has the last one
    /// first, then the others by when they last wrote there. What they put
    /// away is not among them, nor what a computer has that does not answer.
    pub fn recent(&self, front: Option<&(String, u32)>, gone: &[(String, u32)], most: usize) -> Vec<Recent> {
        let mut found = Vec::new();
        for group in self.list.groups.iter().filter(|group| !group.lost()) {
            for entry in &group.rows {
                for agent in entry.agents.iter().filter(|agent| !agent.rings) {
                    let is = |one: &(String, u32)| one.1 == agent.terminal && one.0 == group.name;
                    let there = front.is_some_and(is);
                    if !there && (entry.archived || entry.put_of(agent).is_some()) {
                        continue;
                    }
                    let at = gone.iter().position(is).unwrap_or(usize::MAX);
                    found.push(((!there, at, std::cmp::Reverse(agent.times.wrote)), group, entry, agent));
                }
            }
        }
        found.sort_by_key(|(at, ..)| *at);
        let recent = |(_, group, entry, agent): (_, &Group, &Entry, &Agent)| Recent {
            computer: group.name.clone(),
            terminal: agent.terminal,
            icon: agent.icon,
            hue: agent.hue,
            name: agent.name.clone(),
            project: entry.heading().to_owned(),
            state: agent.state,
            inferred: agent.inferred,
        };
        found.into_iter().take(most).map(recent).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, names, wrote};
    use super::*;
    use crate::rows::{Mark as Placed, Put, Why};

    /// Two projects here, orbit with two conversations and a shell and atlas
    /// with one, and one more on another computer.
    fn three() -> Bar {
        let mut there = listing(&[("ledger", "", "ledger", "main", &[1])]);
        agent(&mut there, 1, "working", "Reading");
        wrote(&mut there, &[(1, 30)]);
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 6]), ("atlas", "", "atlas", "main", &[5])]);
        [1, 2, 5].into_iter().for_each(|id| agent(&mut bar, id, "idle", "Ready"));
        bar.facts.insert(6, Facts { id: 6, program: "zsh".into(), ..Facts::default() });
        wrote(&mut bar, &[(1, 60), (2, 240), (5, 120)]);
        names(&mut bar);
        let other = Group { told: true, ..there.group("workbench", "online", "") };
        bar.groups_changed("local", vec![Group::local(), other]);
        bar
    }

    fn told(recent: Vec<Recent>) -> Vec<(String, u32)> {
        recent.into_iter().map(|one| (one.computer, one.terminal)).collect()
    }

    fn one(computer: &str, terminal: u32) -> (String, u32) {
        (computer.into(), terminal)
    }

    #[test]
    fn those_gone_to_come_first_and_the_others_by_when_their_person_last_wrote_there() {
        let bar = three();
        let (here, there) = (|id| one("local", id), |id| one("workbench", id));
        // Nothing was gone to yet: by when they wrote, on whichever computer.
        assert_eq!(told(bar.recent(None, &[], 8)), [there(1), here(1), here(5), here(2)]);
        // A shell is no conversation, and what is not there any more is not
        // told either.
        let gone = [here(2), here(6), here(9), here(5)];
        assert_eq!(told(bar.recent(Some(&here(2)), &gone, 8)), [here(2), here(5), there(1), here(1)]);
        // The one in front leads, whatever was gone to since elsewhere.
        assert_eq!(told(bar.recent(Some(&here(1)), &gone, 3)), [here(1), here(2), here(5)]);
        let ledger = bar.recent(Some(&there(1)), &[], 1).remove(0);
        assert_eq!((ledger.project.as_str(), ledger.state), ("ledger", State::Working));
        assert!(ledger.is(&there(1)) && !ledger.is(&here(1)));
    }

    #[test]
    fn what_was_put_away_or_does_not_answer_is_left_out_but_for_the_one_in_front() {
        let mut bar = three();
        bar.sidebar.list.marks = vec![(Row::Terminal(1), Placed { put: Put::Done, at: 100, why: Why::Person })];
        bar.groups_changed("local", vec![Group::local(), Group { status: "retrying".into(), ..bar.list.groups[1].clone() }]);
        let here = |id| one("local", id);
        assert_eq!(told(bar.recent(None, &[here(1)], 8)), [here(5), here(2)]);
        assert_eq!(told(bar.recent(Some(&here(1)), &[here(1)], 8)), [here(1), here(5), here(2)]);
    }

    #[test]
    fn the_conversation_in_front_is_that_of_its_own_terminal_and_a_shell_is_none() {
        let mut bar = three();
        // Before anything is gone to, the first Tab is shown.
        assert_eq!(bar.conversation_in_front(), Some(1));
        bar.look_at(2);
        assert_eq!(bar.conversation_in_front(), Some(2));
        bar.look_at(6);
        assert_eq!(bar.conversation_in_front(), None);
    }
}
