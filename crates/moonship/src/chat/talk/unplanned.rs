//! `/plan` with words after it, as a window of before says it: the change of
//! mode, and the words right behind, without waiting for what becomes of the
//! first. Where the agent does not plan, as in its Terminal while it works,
//! they would be worked on as they stand and files changed at once. They are
//! refused for the same reason, and stand in that window's field again.

use super::{J, Talk, Who};
use std::time::{Duration, Instant};

/// A message this soon after the refusal was to be planned.
const BEHIND: Duration = Duration::from_millis(250);

/// The last request that was to have the agent plan: its key, whose it was,
/// and when and why it was refused.
#[derive(Debug)]
pub(super) struct PlanAsked {
    key: String,
    by: String,
    refused: Option<(Instant, String)>,
}

impl Talk {
    /// Notes the choice in `request`, where it is planning first.
    pub(super) fn asked_to_plan(&mut self, who: &Who, key: &str, request: &J) {
        let mode = self.told.arr("options").iter().find(|option| option.str("id") == Some("mode") && request.str("id") == Some("mode"));
        if mode.is_some_and(|mode| mode.arr("choices").iter().any(|choice| choice.flag("plan") && choice.str("id") == request.str("value"))) {
            self.plan = Some(PlanAsked { key: key.to_owned(), by: who.by.clone(), refused: None });
        }
    }

    /// The request with `key` was refused, for `why`.
    pub(super) fn plan_refused(&mut self, key: &str, why: &str) {
        if let Some(plan) = self.plan.as_mut().filter(|plan| plan.key == key) {
            plan.refused = Some((Instant::now(), why.to_owned()));
        }
    }

    /// The answer to the message that `who` sends now with `key`, where it
    /// was to be planned: the same as long as it is asked with that key.
    pub fn unplanned(&mut self, who: &Who, key: &str) -> Option<String> {
        let (at, why) = self.plan.take_if(|plan| plan.by == who.by && plan.refused.is_some())?.refused?;
        let answer = crate::chat::asked::line(key, Err(why.into()));
        (at.elapsed() < BEHIND).then(|| self.remember(key.to_owned(), answer))
    }
}
