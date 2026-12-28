//! The models a person starts an agent with, the one used last first, for
//! the picker to have them on top where the list is long (0.53). Kept for
//! the next launch in a small file of their own, which every window of the
//! App reads. A file of a newer Moonship is neither read nor written over.

use super::agent_picker::Choice;
use super::kept;
use crate::agents::Agent;
use std::{path::PathBuf, sync::Mutex};

const KIND: &str = "models-used";
const VERSION: &str = "1";
/// How many of an agent stand on top, and in how long a list they do: a
/// shorter one is read at a glance as the agent tells it.
pub const FIRST: usize = 3;
const LONG: usize = 8;

/// Which models were used of which agent, the last first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Used {
    of: Vec<(String, String)>,
    newer: bool,
}

static USED: Mutex<Option<Used>> = Mutex::new(None);

fn place() -> Option<PathBuf> {
    kept::path(KIND, &["list"])
}

fn keepable(word: &str) -> bool {
    !word.is_empty() && word.len() <= 200 && !word.contains(['\n', '\r', '\t'])
}

fn read(bytes: &[u8]) -> Used {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines();
    match lines.next() {
        Some(VERSION) => Used { of: lines.filter_map(|line| line.split_once('\t')).filter(|(agent, model)| keepable(agent) && keepable(model)).map(|(agent, model)| (agent.to_owned(), model.to_owned())).collect(), newer: false },
        Some(version) if version.parse::<u32>().is_ok_and(|v| v > 1) => Used { newer: true, ..Used::default() },
        _ => Used::default(),
    }
}

fn with<T>(f: impl FnOnce(&mut Used) -> T) -> T {
    let mut used = USED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(used.get_or_insert_with(|| place().and_then(|place| kept::get(&place)).map_or_else(Used::default, |bytes| read(&bytes))))
}

/// Those used so far: a picker keeps them as they were when it opened, so
/// that no row moves under a press.
pub fn now() -> Used {
    with(|used| used.clone())
}

/// A person chose `model` for `agent`.
pub fn took(agent: Agent, model: &str) {
    if !keepable(model) {
        return;
    }
    with(|used| {
        let before = used.clone();
        used.takes(agent, model);
        if used.newer || *used == before {
            return;
        }
        if let Some(place) = place() {
            let lines = used.of.iter().map(|(agent, model)| format!("{agent}\t{model}"));
            let _ = kept::put(&place, std::iter::once(VERSION.to_owned()).chain(lines).collect::<Vec<_>>().join("\n").as_bytes());
        }
    });
}

impl Used {
    fn takes(&mut self, agent: Agent, model: &str) {
        self.of.retain(|(of, had)| (of.as_str(), had.as_str()) != (agent.name(), model));
        self.of.insert(0, (agent.name().to_owned(), model.to_owned()));
        let mut held = 0;
        self.of.retain(|(of, _)| of != agent.name() || {
                held += 1;
                held <= FIRST
            });
    }

    /// The models of a list, with those used last on top, after its
    /// "Default". A short list stays as the agent tells it.
    pub fn first(&self, agent: Agent, mut choices: Vec<Choice>) -> Vec<Choice> {
        let lead = usize::from(choices.first().is_some_and(|choice| choice.value.is_empty()));
        if choices.len() - lead <= LONG {
            return choices;
        }
        let mut to = lead;
        for (_, model) in self.of.iter().filter(|(of, _)| of == agent.name()) {
            if let Some(at) = choices.iter().skip(to).position(|choice| choice.value == *model) {
                let choice = choices.remove(to + at);
                choices.insert(to, choice);
                to += 1;
            }
        }
        choices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(ids: &[String]) -> Vec<Choice> {
        ids.iter().map(|id| Choice { name: id.clone(), about: String::new(), value: id.clone(), holds: false }).collect()
    }

    #[test]
    fn the_three_used_last_stand_first_in_a_long_list_and_a_short_one_stays() {
        let mut used = Used::default();
        for model in ["m2", "gone", "m9", "m5", "m2"] {
            used.takes(Agent::Codex, model);
        }
        used.takes(Agent::Claude, "m7");
        let ids: Vec<String> = std::iter::once(String::new()).chain((1..=10).map(|n| format!("m{n}"))).collect();
        let values = |choices: Vec<Choice>| choices.into_iter().map(|choice| choice.value).collect::<Vec<_>>().join(" ");
        assert_eq!(values(used.first(Agent::Codex, list(&ids))), " m2 m5 m9 m1 m3 m4 m6 m7 m8 m10");
        assert_eq!(values(used.first(Agent::Codex, list(&ids[..9]))), " m1 m2 m3 m4 m5 m6 m7 m8");
        assert_eq!(values(used.first(Agent::Pi, list(&ids[1..]))), "m1 m2 m3 m4 m5 m6 m7 m8 m9 m10");
        // What is written is read back, and a file of a newer one is let be.
        let lines = used.of.iter().map(|(agent, model)| format!("\n{agent}\t{model}")).collect::<String>();
        assert_eq!(read(format!("1{lines}").as_bytes()), used);
        assert!(read(b"2\nother").newer);
    }
}
