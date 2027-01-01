//! What works in the background ends with the agent's program: with a fault
//! of it, a Stop that had to end it, a restart of the computer (0.51). Nobody
//! says so to its person, who goes on waiting for it. So the journal has what
//! works there as it begins, and its head knows which that is; once the
//! program is gone a note names it, with Continue. Claude Code tells its agent
//! by itself, as it opens the conversation again, what had not ended and how
//! to go on with it.

use super::{Duration, Instant, J, Talk, carry_on};
use crate::chat::lost;
use crate::sys;

/// The members of the head: the steps that work in the background, and when
/// the chat's Terminal was closed as something was under way.
const WORKS: &str = "works";
const CLOSED: &str = "closed";

#[derive(Debug, Default)]
pub(super) struct Lost {
    /// The steps that work in the background, as the journal has them.
    works: Vec<String>,
    /// These are not what its head says.
    stale: bool,
    /// Why the turn that was open as this program began was cut off, or what
    /// worked beside it ended.
    pub cause: Option<Cause>,
    /// The note that named what ended just now, without why.
    said: Option<Said>,
}

#[derive(Debug)]
struct Said {
    note: String,
    items: Vec<J>,
    at: Instant,
}

/// So long before its Terminal is heard to close the agent's program can have
/// ended for that: both are told at once.
const TOGETHER: Duration = Duration::from_secs(5);

/// What ended a program that did not end by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cause {
    Restart,
    Closed,
}

impl Cause {
    /// As a note says it: of a turn it cut off, else by itself.
    pub fn words(self, turn: bool) -> &'static str {
        match (self, turn) {
            (Cause::Restart, true) => "This computer restarted before the turn ended.",
            (Cause::Restart, false) => "This computer restarted.",
            (Cause::Closed, true) => "Its Terminal was closed before the turn ended.",
            (Cause::Closed, false) => "Its Terminal was closed.",
        }
    }
}

/// Whether this computer started again after `began`.
pub(super) fn restarted_since(began: f64) -> bool {
    sys::booted_at().is_some_and(|at| at as f64 / 1000.0 > began)
}

impl Talk {
    /// Whether the journal has to have step `item` though it goes on: it
    /// works in the background from now on. Its head knows that first, as
    /// nobody would end a step that the head does not name.
    pub(super) fn begins_to_work(&mut self, item: &J) -> bool {
        let id = item.str("id").unwrap_or_default();
        let works = item.str("kind") == Some("step") && item.str("state") == Some("doing") && item.flag("background") && item.get("in").is_none();
        if !works || self.helper || self.head.str("agent") != Some("claude") || self.told.flag("follows") || self.lost.works.iter().any(|one| one == id) {
            return false;
        }
        self.lost.works.push(id.to_owned());
        self.lost.stale = true;
        self.keep_works();
        true
    }

    /// An item as it is put: what ended in the background works no more.
    pub(super) fn may_have_ended(&mut self, item: &J) {
        if item.str("kind") == Some("step") && item.str("state") != Some("doing") {
            self.works_no_more(&[item.str("id").unwrap_or_default().to_owned()]);
        }
    }

    pub(super) fn works_no_more(&mut self, ids: &[String]) {
        let before = self.lost.works.len();
        self.lost.works.retain(|one| !ids.contains(one));
        self.lost.stale |= self.lost.works.len() < before;
    }

    /// The journal's head knows what works in the background.
    pub(super) fn keep_works(&mut self) {
        if std::mem::take(&mut self.lost.stale) {
            let works = J::Arr(self.lost.works.iter().map(|id| J::from(id.as_str())).collect());
            self.set_head(WORKS, works);
        }
    }

    /// The program that had this conversation before is gone: what ended it,
    /// and what worked in its background then. The turn that was open began
    /// at `turn`.
    pub(super) fn find_lost(&mut self, turn: Option<f64>) {
        // Those of the turn that the agent's own record told of, too, and those
        // that a program of before wrote down and had not in its head yet.
        let mut ids: Vec<String> = self.head.arr(WORKS).iter().filter_map(J::as_str).map(str::to_owned).collect();
        let written = self.entries.iter().filter(|entry| entry.kind == "step" && entry.item.is_some()).map(|entry| entry.id.clone());
        for id in std::mem::take(&mut self.lost.works).into_iter().chain(written) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let works: Vec<J> = ids.iter().filter_map(|id| self.item(id)).filter(|item| item.str("state") == Some("doing")).collect();
        let began = turn.or_else(|| works.iter().filter_map(|item| item.num("began")).reduce(f64::max));
        self.lost.cause = match began {
            Some(began) if restarted_since(began) => Some(Cause::Restart),
            Some(began) if self.head.num(CLOSED).is_some_and(|at| at >= began) => Some(Cause::Closed),
            _ => None,
        };
        let ids: Vec<String> = works.iter().filter_map(|item| item.str("id").map(str::to_owned)).collect();
        for mut item in works {
            item.remove("stop");
            self.put(item.with("state", "stopped"));
        }
        self.lose(&ids, turn.is_some());
        // Only now: a program that ends before that leaves them to the next.
        for key in [WORKS, CLOSED] {
            if self.head.get(key).is_some_and(|value| *value != J::Null) {
                self.set_head(key, J::Null);
            }
        }
    }

    /// The Terminal of this chat is closed now: whoever opens it again reads
    /// what that ended.
    pub fn closes(&mut self) {
        if self.running.is_some() || !self.lost.works.is_empty() {
            self.set_head(CLOSED, J::Num(super::js::now_ms()));
        }
        // Its agent heard of it first, and was gone before anybody knew why.
        if let Some(said) = self.lost.said.take().filter(|said| said.at.elapsed() < TOGETHER) {
            let note = lost::note(&said.note, Cause::Closed.words(false), &self.agent_name(), said.items);
            self.put(note);
        }
    }

    fn agent_name(&self) -> String {
        self.head.str("name").filter(|name| !name.is_empty()).unwrap_or("the agent").to_owned()
    }

    /// The agent's program ended, and with it steps `ids`, which worked in the
    /// background: a note names them. With `turn` one was cut off beside them,
    /// of which nothing else says so.
    pub(super) fn lose(&mut self, ids: &[String], turn: bool) {
        let items: Vec<J> = ids.iter().filter_map(|id| self.item(id)).filter(|item| item.get("in").is_none()).collect();
        if items.is_empty() {
            return;
        }
        let id = self.new_id();
        let before = match self.lost.cause {
            None if !turn => {
                self.lost.said = Some(Said { note: id.clone(), items: items.clone(), at: Instant::now() });
                ""
            }
            cause => cause.map_or(carry_on::CUT, |cause| cause.words(turn)),
        };
        self.put(lost::note(&id, before, &self.agent_name(), items));
    }
}

#[cfg(test)]
mod tests;
