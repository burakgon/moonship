//! The sub-agents of an Antigravity's conversation while they work. The
//! step that begins some is done at once, and each goes on in a
//! conversation of its own, which says whether it works: while one does,
//! that step is at work again, past the end of its own turn too.

use super::Joined;
use crate::chat::js::{self, J};
use std::collections::HashSet;

/// A step that began sub-agents.
#[derive(Debug)]
pub(super) struct Helped {
    /// The step as it is told without them.
    step: J,
    /// Those of them that work, by their conversations, and since when.
    at: HashSet<String>,
    began: f64,
    /// How those that worked ended, and how long they did; none where that
    /// is not known.
    over: Option<(&'static str, f64)>,
}

impl Helped {
    /// Whether the sub-agent `kid` works on it.
    pub(super) fn by(&self, kid: &str) -> bool {
        self.at.contains(kid)
    }

    fn shown(&self) -> J {
        let mut step = self.step.clone();
        if !self.at.is_empty() {
            step.remove("ms");
            return step.with("title", "Asking a sub-agent").with("state", "doing").with("background", true).with("began", self.began);
        }
        match self.over {
            Some((how, ms)) => step.with("state", how).with("ms", ms).with("background", true).with("began", self.began),
            None => step,
        }
    }
}

impl Joined {
    /// How many steps have sub-agents at work.
    pub(super) fn helpers_at_work(&self) -> usize {
        self.helped.values().filter(|helped| !helped.at.is_empty()).count()
    }

    /// Whether sub-agents work on `step`.
    pub(super) fn is_helped(&self, step: &str) -> bool {
        self.helped.get(step).is_some_and(|helped| !helped.at.is_empty())
    }

    /// The step called `id`, done at `when`, began sub-agents: among its
    /// `items` it is as far as they are.
    pub(super) fn helps(&mut self, id: &str, when: f64, items: &mut [J]) {
        let Some(item) = items.iter_mut().find(|item| item.str("id") == Some(id)) else { return };
        let helped = self.helped.entry(id.to_owned()).or_insert_with(|| Helped { step: J::Null, at: HashSet::new(), began: when, over: None });
        helped.step = item.clone();
        *item = helped.shown();
    }

    /// What the conversation of the sub-agent `kid` tells: whether it works.
    pub(super) fn helper_told(&mut self, kid: &str, update: &J) {
        let Some(status) = update.str("status") else { return };
        let how = match update.get("executorMetadata").and_then(|ended| ended.str("terminationReason")) {
            Some("EXECUTOR_TERMINATION_REASON_USER_CANCELED") => "stopped",
            Some("EXECUTOR_TERMINATION_REASON_ERROR") => "failed",
            _ => "done",
        };
        self.helper_is(kid, status != "CASCADE_RUN_STATUS_IDLE", Some(how));
    }

    /// Whether the sub-agent `kid` works now, else how it ended: none where
    /// nothing is heard of it any more.
    pub(super) fn helper_is(&mut self, kid: &str, works: bool, how: Option<&'static str>) {
        let Some(helped) = self.parents.get(kid).and_then(|(step, _)| self.helped.get_mut(step)) else { return };
        if works {
            if !helped.at.insert(kid.to_owned()) {
                return;
            }
            // Given more once they had all ended.
            if helped.at.len() == 1 && helped.over.take().is_some() {
                helped.began = js::now_ms();
            }
        } else {
            if !helped.at.remove(kid) {
                return;
            }
            // Of several the step is done once each is.
            let before = helped.over.map(|(how, _)| how).filter(|how| *how != "done");
            helped.over = how.map(|how| (before.unwrap_or(how), (js::now_ms() - helped.began).max(0.0)));
        }
        let step = helped.shown();
        self.tell(step);
    }
}

#[cfg(test)]
mod tests;
