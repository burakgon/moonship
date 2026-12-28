//! What is missing of a finished turn that was told folded (0.48): asked for
//! once the person opens it, goes to a step of it or looks for something in
//! the conversation. Until all of it is here the turn stands as it did.

use super::feed::{Act, Body, Row, together};
use super::view::{Frame, Talk};
use crate::chat::js::J;
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// How long it may take until the turn says that it is coming.
const SLOW: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
pub(super) struct Missing {
    /// The request on its way: its key, its turn, and since when that is
    /// awaited.
    asked: Option<(String, String, Instant)>,
    /// Wanted though they are not opened: a sub-agent's step in them is.
    wanted: HashSet<String>,
    /// The step to go to once its turn is here, and that turn.
    then: Option<(String, String)>,
    /// Those the program gave no answer for.
    refused: HashSet<String>,
}

impl Talk {
    /// Opens a turn, with those it is shown as one with and what followed each
    /// message sent into them.
    pub(super) fn open_turn(&mut self, turn: &str) {
        let all = together(&self.conv, turn);
        self.opened.followed.retain(|_, of| !all.contains(of));
        self.opened.turns.extend(all);
        self.opened.rev += 1;
    }

    /// Whether a turn stands open, or what followed a message sent into it.
    pub(super) fn stands_open(&self, turn: &str) -> bool {
        let all = together(&self.conv, turn);
        all.iter().any(|turn| self.opened.turns.contains(turn)) || self.opened.followed.values().any(|of| all.contains(of))
    }

    /// Opens or shuts what a press asks for; whether it opens or shuts
    /// anything. Turns that are shown as one do together, with all in them;
    /// what followed one message does alone.
    pub(super) fn toggle(&mut self, act: &Act) -> bool {
        let Act::Turn(turn) = act else {
            if let Act::Part(turn, _) = act {
                let lacking = self.conv.lacking();
                self.missing.wanted.extend(together(&self.conv, turn).into_iter().filter(|turn| lacking.contains(turn.as_str())));
            }
            // Edits of a file that were opened one by one, each as it stood
            // alone, shut with the one row they are by now.
            if let Act::Step(step) = act
                && self.opened.steps.contains(step)
            {
                for edit in self.changes_under(step) {
                    self.opened.steps.remove(&edit);
                }
            }
            return self.opened.toggle(act);
        };
        let all = together(&self.conv, turn);
        if all.iter().any(|turn| self.opened.turns.contains(turn)) {
            self.opened.turns.retain(|turn| !all.contains(turn));
            self.opened.followed.retain(|_, of| !all.contains(of));
            self.opened.rev += 1;
        } else {
            self.open_turn(turn);
        }
        true
    }

    /// The other edits whose changes stand under the row that step `step`
    /// opened.
    fn changes_under(&self, step: &str) -> Vec<String> {
        let rows = self.built.as_ref().map_or(&[][..], |(_, built)| &built.rows);
        let row = |row: &Row| row.part == 0 && matches!(&row.act, Some(Act::Step(of)) if of == step);
        let Some(at) = rows.iter().position(row) else { return vec![] };
        rows[at + 1..].iter().take_while(|row| matches!(row.body, Body::Change { .. })).map(|row| row.id.clone()).filter(|edit| edit != step).collect()
    }

    /// Has the turn that is awaited say that it is coming, once that takes
    /// long; whether it says so from now on.
    pub(super) fn turn_is_slow(&mut self) -> bool {
        let Some((_, turn, since)) = &self.missing.asked else { return false };
        let says = self.opened.coming.is_none() && since.elapsed() >= SLOW && self.stands_open(turn);
        if says {
            self.opened.coming = Some(turn.clone());
            self.opened.rev += 1;
        }
        says
    }

    /// Whether more of what is held folds in turns that are still to come.
    pub(super) fn turns_come(&self) -> bool {
        let lacking = self.conv.lacking();
        self.line.is_some() && self.lost.is_none() && self.conv.items.iter().any(|item| item.kind == "turn" && lacking.contains(item.id.as_str()) && !self.missing.refused.contains(&item.id))
    }

    /// Asks for what is missing of the turns that stand open, one after the
    /// other from the newest on; and after them of all while something is
    /// looked for.
    pub(super) fn complete(&mut self) {
        if self.missing.asked.is_some() {
            self.turn_is_slow();
            return;
        }
        let seeks = self.find.as_ref().is_some_and(super::find::Find::reads_all);
        // The card of the conversation says which files the last turn changed.
        let tells = self.reading.about.is_some();
        if self.line.is_none() || self.lost.is_some() || !seeks && !tells && self.opened.turns.is_empty() && self.missing.wanted.is_empty() {
            return;
        }
        let lacking = self.conv.lacking();
        if lacking.is_empty() {
            return;
        }
        let last = self.conv.items.iter().rfind(|item| item.kind == "turn").filter(|_| tells).map(|turn| turn.id.as_str());
        let turns = || self.conv.items.iter().rev().map(|item| (&item.kind, item.id.as_str())).filter(|(kind, id)| *kind == "turn" && lacking.contains(id) && !self.missing.refused.contains(*id));
        let awaited = |id: &str| last == Some(id) || self.opened.turns.contains(id) || self.missing.wanted.contains(id);
        let turn = turns().find(|(_, id)| awaited(id)).or_else(|| turns().next().filter(|_| seeks)).map(|(_, id)| id.to_owned());
        if let Some(turn) = turn {
            self.ask_turn(turn, None, Instant::now());
        }
    }

    fn ask_turn(&mut self, turn: String, before: Option<&str>, since: Instant) {
        let mut request = J::obj().with("do", "page").with("turn", turn.as_str()).with("count", crate::chat::PAGE_MAX as u64);
        if let Some(before) = before {
            request.set("before", before);
        }
        let key = self.ask(request);
        self.missing.asked = Some((key, turn, since));
        self.waker.wake_after(SLOW + Duration::from_millis(5));
    }

    /// Takes in the answer to such a request; whether it is one.
    pub(super) fn turn_told(&mut self, key: &str, answer: &J) -> bool {
        let Some((_, turn, since)) = self.missing.asked.take_if(|(asked, ..)| asked == key) else { return false };
        // It was let go of since.
        if self.conv.get(&turn).is_none() {
            return true;
        }
        if answer.get("error").is_some() {
            self.missing.refused.insert(turn.clone());
        } else if !self.conv.whole_turn(&turn, answer) {
            let first = answer.arr("items").first().and_then(|item| item.str("id"));
            self.ask_turn(turn, first, since);
            return true;
        }
        self.missing.wanted.remove(&turn);
        let all = together(&self.conv, &turn);
        if self.opened.turns.contains(&turn) {
            self.hold_opening(&Act::Turn(all[0].clone()));
        }
        for (message, of) in self.opened.followed.clone().into_iter().filter(|(_, of)| all.contains(of)) {
            self.hold_opening(&Act::Part(of, message));
        }
        if self.opened.coming.take().is_some() {
            self.opened.rev += 1;
        }
        if let Some((_, step)) = self.missing.then.take_if(|(of, _)| *of == turn) {
            self.open_at(&turn, Some(&step));
        }
        true
    }

    /// The step `id` was opened: what a sub-agent did in it may be missing.
    pub(super) fn wants_inside(&mut self, id: &str) {
        let Some(step) = self.conv.get(id).filter(|step| step.str("verb") == "agent" && self.opened.steps.contains(id)) else { return };
        if let Some(turn) = step.turn.as_deref().and_then(|turn| self.conv.get(turn)).filter(|turn| self.conv.lacks(turn)) {
            let turn = turn.id.clone();
            self.missing.wanted.insert(turn);
        }
    }

    /// Whether item `id` is not in sight for the rest of its turn, which was
    /// opened for it and comes first.
    pub(super) fn awaits(&mut self, frame: &Frame, id: &str) -> bool {
        let Some(item) = self.conv.get(id) else { return false };
        let outer = item.inside.as_deref().and_then(|step| self.conv.get(step)).unwrap_or(item);
        let comes = |turn: &String| self.opened.turns.contains(turn) && !self.missing.refused.contains(turn) && self.conv.get(turn).is_some_and(|turn| self.conv.lacks(turn));
        outer.turn.as_deref().is_some_and(|turn| together(&self.conv, turn).iter().any(comes)) && !self.rows(frame.width()).rows.iter().any(|row| row.id == id)
    }

    /// Has what is missing of `turn` come; whether there is any, and somebody
    /// to ask for it.
    pub(super) fn misses(&mut self, turn: &str) -> bool {
        let comes = self.line.is_some() && !self.missing.refused.contains(turn) && self.conv.lacking().contains(turn);
        if comes {
            self.missing.wanted.insert(turn.to_owned());
        }
        comes
    }

    /// Goes to `step` once its turn is here; whether that has to come first.
    pub(super) fn goes_after(&mut self, turn: &str, step: &str) -> bool {
        let comes = self.conv.get(step).is_none() && !self.missing.refused.contains(turn) && self.conv.get(turn).is_some_and(|turn| self.conv.lacks(turn));
        if comes {
            self.missing.then = Some((turn.to_owned(), step.to_owned()));
        }
        comes
    }
}

#[cfg(test)]
mod tests {
    /// All of a turn told folded is asked for as one part of it opens.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_followed_a_message_sent_into_a_turn_comes_as_that_is_opened() {
        use super::super::asking::tests::heard::hears;
        use super::*;
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("c"), true);
        let turn = r#"{"id":"t","kind":"turn","at":1,"ms":9000,"end":"done","keeps":["x"],"parts":[{"ms":4000,"steps":1},{"from":"m","ms":5000,"steps":6}]},{"id":"m","kind":"user","turn":"t","at":2,"text":"And the phone"},{"id":"x","kind":"text","turn":"t","at":9,"text":"Both."}"#;
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e","chat":"c","part":{"from":1,"more":false,"left":{"t":7}}}"#.into(), format!(r#"{{"n":1,"set":[{turn}]}}"#), r#"{"n":1,"ready":true}"#.into()]);
        assert!(talk.toggle(&Act::Part("t".into(), "m".into())));
        assert!(talk.missing.wanted.contains("t") && talk.stands_open("t"));
        // It says that it comes where that takes long.
        talk.missing.asked = Some(("k".into(), "t".into(), Instant::now() - SLOW));
        assert!(talk.turn_is_slow());
        let words: Vec<String> = talk.rows(700.).rows.iter().map(super::super::feed::words).collect();
        assert_eq!(words[..4], ["Worked for 9 s · 7 steps", "And the phone", "Continued for 5 s · 6 steps", "Opening 6 steps"]);
    }
}
