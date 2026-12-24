//! When the turns of a conversation in its Terminal ran, as the agent's own
//! record tells it, and what is told of their files. Those are kept beside
//! the Core, which knows no turns (`chat::kept`), and are found by these
//! times. A chat with a program of its own keeps the files of its turns
//! itself, and none of this.

use super::*;
use crate::chat::kept;

#[derive(Debug, Default)]
pub struct Times {
    turns: HashMap<String, Time>,
    /// The person's own commands: the turn each ran in, if in one, and when.
    ran: HashMap<String, (Option<String>, f64)>,
    /// How often any of it changed.
    changed: u64,
}

#[derive(Debug, Default)]
struct Time {
    began: f64,
    ended: Option<f64>,
    files: Option<kept::Files>,
}

impl Times {
    /// What `item` tells of them.
    pub(super) fn note(&mut self, item: &J) {
        let Some(id) = item.str("id") else { return };
        let number = |key: &str| item.num(key).unwrap_or_default();
        match item.str("kind") {
            Some("turn") => {
                let began = number("began");
                let ended = item.str("end").map(|_| began + number("ms"));
                let time = self.turns.entry(id.to_owned()).or_insert_with(|| Time { began: f64::NAN, ..Time::default() });
                if (time.began, time.ended) != (began, ended) {
                    (time.began, time.ended) = (began, ended);
                    self.changed += 1;
                }
            }
            Some("step") if item.str("by") == Some("you") => {
                let ran = (item.str("turn").map(str::to_owned), number("began"));
                if self.ran.get(id) != Some(&ran) {
                    self.ran.insert(id.to_owned(), ran);
                    self.changed += 1;
                }
            }
            _ => {}
        }
    }

    /// Items `ids` are gone from the conversation.
    pub(super) fn gone(&mut self, ids: &[String]) {
        for id in ids {
            self.turns.remove(id);
            self.ran.remove(id);
        }
        self.changed += 1;
    }
}

impl Talk {
    /// Notes from now on when its turns run.
    pub fn keep_times(&mut self) {
        self.times = Some(Times::default());
    }

    /// How often that changed: `times_there` tells the same until it does.
    pub fn times_changed(&self) -> u64 {
        self.times.as_ref().map_or(0, |times| times.changed)
    }

    /// The turns of the conversation the Terminal shows, in their order, and
    /// when the person ran commands of their own there.
    pub fn times_there(&self) -> kept::Told {
        let mut told = kept::Told::default();
        let Some(times) = &self.times else { return told };
        if self.head.str("agent") == Some("pi") {
            told.held = kept::HOLD_MOST.as_millis() as f64;
        }
        let mut at: HashMap<&str, usize> = HashMap::new();
        for entry in self.entries.iter().filter(|entry| entry.at >= self.since && entry.kind == "turn") {
            let Some(time) = times.turns.get(&entry.id) else { continue };
            at.insert(&entry.id, told.turns.len());
            told.turns.push(kept::Turn { id: entry.id.clone(), began: time.began, ended: time.ended, ran: false });
        }
        for entry in self.entries.iter().filter(|entry| entry.at >= self.since && entry.kind == "step") {
            match times.ran.get(&entry.id) {
                Some((Some(turn), _)) => {
                    if let Some(turn) = at.get(turn.as_str()).and_then(|&turn| told.turns.get_mut(turn)) {
                        turn.ran = true;
                    }
                }
                Some((None, began)) => told.ran.push(*began),
                None => {}
            }
        }
        told
    }

    /// What is kept of the files of each of these turns, whatever was told
    /// of it before. Turn `late` ended a moment ago and those after it are
    /// still being kept: what ran in it comes with them (`records`).
    pub fn files_there(&mut self, all: Vec<(String, Option<kept::Files>)>, late: Option<&str>) {
        let Some(times) = self.times.as_mut() else { return };
        let mut changed = Vec::new();
        for (turn, files) in all {
            let Some(time) = times.turns.get_mut(&turn).filter(|time| time.files != files) else { continue };
            let counted = time.files.as_ref().is_some_and(|files| files.counts.is_some());
            time.files.clone_from(&files);
            changed.push((turn, files, counted));
        }
        if changed.is_empty() {
            return;
        }
        let together = self.together(changed.iter().map(|(turn, ..)| turn.as_str()));
        for (turn, files, counted) in changed {
            let Some(mut item) = self.item(&turn) else { continue };
            let waits = late == Some(turn.as_str());
            if !waits {
                self.looked(&turn, files.as_ref().and_then(|files| files.look));
            }
            let (checkpoint, counts) = files.map_or((J::obj(), None), |files| (files.checkpoint, files.counts));
            item.set(CHECKPOINT, checkpoint);
            if let Some((files, add, del)) = counts.or(counted.then_some((0, 0, 0))) {
                item.set("files", files);
                item.set("add", add);
                item.set("del", del);
            }
            if !waits && self.record_due(&item) {
                item = self.recorded(item, &together);
            }
            self.put(item);
        }
    }
}
