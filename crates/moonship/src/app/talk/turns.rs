//! What is missing of a finished turn that was told folded (0.48): asked for
//! once the person opens it, goes to a step of it or looks for something in
//! the conversation. Until all of it is here the turn stands as it did, and
//! says that it is coming, or that it could not be loaded.

use super::earlier::{Awaited, pressed};
use super::feed::{Act, Body, Row, together};
use super::view::{Frame, Talk};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Default)]
pub(super) struct Missing {
    /// The request on its way, and its turn.
    asked: Option<(Awaited, String)>,
    /// The turns of those given up, by their keys: they may be answered yet.
    late: HashMap<String, String>,
    /// Wanted though they are not opened: a sub-agent's step in them is.
    wanted: HashSet<String>,
    /// The step to go to once its turn is here, and that turn.
    then: Option<(String, String)>,
    /// Those that could not be loaded.
    refused: HashSet<String>,
    /// The last turn, which was stopped and stands open for that, and whether
    /// the person opened or shut it since.
    stopped: Option<(String, bool)>,
}

impl Missing {
    /// The chat is connected: what could not be loaded can be asked for.
    pub fn anew(&mut self) {
        self.refused.clear();
    }

    /// The person opens or closes `turn`: that asks for it as any other.
    pub fn wanted_again(&mut self, turn: &str) {
        self.refused.remove(turn);
    }
}

impl Talk {
    /// The last turn stands open where it was stopped: what was left undone is
    /// what comes next. Once another begins it is shut, but not where its
    /// person opened or shut it.
    pub(super) fn stopped_stands(&mut self) {
        let last = self.conv.items.iter().rfind(|item| item.kind == "turn").map(|turn| (turn.id.clone(), turn.str("end") == "stopped"));
        if let Some((turn, by_hand)) = self.missing.stopped.take_if(|(turn, _)| last.as_ref().is_none_or(|(last, stopped)| last != turn || !stopped))
            && !by_hand
        {
            let all = together(&self.conv, &turn);
            self.opened.turns.retain(|turn| !all.contains(turn));
            self.opened.rev += 1;
        }
        if let Some((turn, true)) = last
            && self.missing.stopped.is_none()
        {
            let stood = self.stands_open(&turn);
            if !stood {
                self.open_turn(&turn);
            }
            self.missing.stopped = Some((turn, stood));
        }
    }

    /// Opens a turn, with those it is shown as one with and what followed each
    /// message sent into them.
    pub(super) fn open_turn(&mut self, turn: &str) {
        let all = together(&self.conv, turn);
        self.opened.followed.retain(|_, of| !all.contains(of));
        self.opened.turns.extend(all);
        self.opened.rev += 1;
    }

    /// Has the rows of hidden kinds of a turn stand there, or no more, and of
    /// those that are shown as one with it.
    pub(super) fn reveal(&mut self, turn: &str, shows: bool) {
        let all = together(&self.conv, turn);
        self.opened.revealed.retain(|turn| !all.contains(turn));
        if shows {
            self.opened.revealed.extend(all);
        }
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
        if let Some((_, by_hand)) = self.missing.stopped.as_mut().filter(|(stopped, _)| all.contains(stopped)) {
            *by_hand = true;
        }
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
    /// long, and each that is not to be had that it could not be loaded;
    /// whether one says something else from now on.
    pub(super) fn turns_stand(&mut self) -> bool {
        if self.lost.is_none()
            && let Some((asked, turn)) = self.missing.asked.take_if(|(asked, _)| asked.long())
        {
            self.missing.refused.insert(turn.clone());
            self.missing.late.insert(asked.key, turn);
        }
        let cut_off = self.cut_off();
        let coming = self.missing.asked.as_ref().filter(|(asked, turn)| !cut_off && asked.slow() && self.stands_open(turn)).map(|(_, turn)| turn.clone());
        let unloaded = if cut_off || !self.missing.refused.is_empty() {
            let lacking = self.conv.lacking();
            let is = |turn: &String| lacking.contains(turn.as_str()) && (cut_off || self.missing.refused.contains(turn));
            let followed = self.opened.followed.values().flat_map(|of| together(&self.conv, of));
            self.opened.turns.iter().cloned().chain(followed).filter(is).collect()
        } else {
            HashSet::new()
        };
        let says = (&coming, &unloaded) != (&self.opened.coming, &self.opened.unloaded);
        if says {
            (self.opened.coming, self.opened.unloaded) = (coming, unloaded);
            self.opened.rev += 1;
        }
        says
    }

    /// The steps of `turn`, and of those it is shown as one with, are asked
    /// for once more, as somebody pressed the button that offers it.
    pub(super) fn turn_again(&mut self, turn: &str) {
        let lacking = self.conv.lacking();
        let on_its_way = |turn: &str| self.missing.asked.as_ref().is_some_and(|(_, asked)| asked == turn);
        let again: Vec<String> = together(&self.conv, turn).into_iter().filter(|turn| lacking.contains(turn.as_str()) && !on_its_way(turn)).collect();
        for turn in &again {
            self.missing.wanted_again(turn);
            self.missing.wanted.insert(turn.clone());
        }
        if let Some(turn) = again.last().filter(|_| self.missing.asked.is_none()) {
            self.ask_turn(turn.clone(), None, pressed());
        }
        self.turns_stand();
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
        self.turns_stand();
        if self.missing.asked.is_some() {
            return;
        }
        let seeks = self.find.as_ref().is_some_and(super::find::Find::reads_all);
        // The card of the conversation says which files the last turn changed.
        let tells = self.reading.about.is_some() || super::reading::card().has(crate::settings::card::Part::Beside);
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
        self.missing.asked = Some((Awaited::new(key, since), turn));
        self.wakes_for_awaited();
    }

    /// Takes in the answer to such a request; whether it is one.
    pub(super) fn turn_told(&mut self, key: &str, answer: &J) -> bool {
        let asked = self.missing.asked.take_if(|(asked, _)| asked.key == key).map(|(asked, turn)| (turn, asked.since));
        let Some((turn, since)) = asked.or_else(|| Some((self.missing.late.remove(key)?, Instant::now()))) else { return false };
        // It was let go of since.
        if self.conv.get(&turn).is_none() {
            return true;
        }
        if answer.get("error").is_some() {
            self.missing.refused.insert(turn.clone());
        } else if self.conv.whole_turn(&turn, answer) {
            self.missing.refused.remove(&turn);
        } else if self.missing.asked.is_some() {
            // One given up that is answered as another is asked for: the rest
            // of it comes after that.
            self.missing.refused.remove(&turn);
            self.missing.wanted.insert(turn);
            return true;
        } else {
            self.missing.refused.remove(&turn);
            let first = answer.arr("items").first().and_then(|item| item.str("id"));
            self.ask_turn(turn, first, since);
            return true;
        }
        self.missing.wanted.remove(&turn);
        let all = together(&self.conv, &turn);
        if self.stands_open(&turn) && self.missing.asked.is_none() {
            // One that is shown as one with it comes right after: until then
            // it goes on saying so.
            let lacking = self.conv.lacking();
            if let Some(next) = all.iter().rfind(|turn| lacking.contains(turn.as_str()) && !self.missing.refused.contains(*turn)) {
                self.ask_turn(next.clone(), None, since);
            }
        }
        if self.opened.turns.contains(&turn) {
            self.hold_opening(&Act::Turn(all[0].clone()));
        }
        for (message, of) in self.opened.followed.clone().into_iter().filter(|(_, of)| all.contains(of)) {
            self.hold_opening(&Act::Part(of, message));
        }
        self.turns_stand();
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::hears;
    use super::super::feed::{Act, words};
    use super::super::line::{Heard, Line};
    use super::super::long::drawn::{chat, draw, frame};
    use super::super::view::Hit;
    use super::*;
    use std::time::Duration;

    const FAILED: &str = "Could not load the steps.";

    /// Two turns that were told folded.
    fn folded() -> Talk {
        let turn = |n: usize| {
            let at = n * 10;
            format!(
                r#"{{"id":"u{n}","kind":"user","at":{at},"text":"Look at it","state":"sent"}},{{"id":"t{n}","kind":"turn","at":{},"began":0,"ms":61000,"end":"done"}},{{"id":"a{n}","kind":"text","turn":"t{n}","at":{},"text":"It is mended."}}"#,
                at + 1,
                at + 9
            )
        };
        let mut talk = chat(&[
            r#"{"hello":1,"epoch":"e1","chat":"c","part":{"from":10,"more":false,"left":{"t1":3,"t2":1}}}"#.into(),
            format!(r#"{{"n":1,"set":[{},{}]}}"#, turn(1), turn(2)),
            r#"{"n":1,"ready":true}"#.into(),
        ]);
        talk.line = Some(Line::mute());
        talk
    }

    fn asked(talk: &Talk) -> Vec<J> {
        talk.asked.iter().map(|(_, request)| request).filter(|request| request.str("turn").is_some()).cloned().collect()
    }

    fn hears_of(talk: &mut Talk, asked: &J, answer: &str) {
        hears(talk, &[format!(r#"{{"re":"{}",{answer}}}"#, asked.str("key").unwrap())]);
        draw(talk);
    }

    fn steps(turn: usize, of: std::ops::RangeInclusive<usize>, more: bool) -> String {
        let step = |k: usize| format!(r#"{{"id":"s{turn}-{k}","kind":"step","turn":"t{turn}","at":{},"verb":"read","title":"Read","what":"src/part{k}.rs","state":"done"}}"#, turn * 10 + 1 + k);
        format!(r#""ok":true,"more":{more},"items":[{}]"#, of.map(step).collect::<Vec<_>>().join(","))
    }

    /// What stands in the place of the steps of a turn.
    fn stands(talk: &Talk, turn: &str) -> Option<String> {
        talk.built.as_ref().unwrap().1.rows.iter().find(|row| row.id == turn && row.part == 12).map(words)
    }

    fn turns(talk: &mut Talk, turn: &str) {
        talk.press(&Hit::Act(Act::Turn(turn.into())));
        draw(talk);
    }

    /// A press on the button in the place of its steps.
    fn again(talk: &mut Talk, turn: &str) {
        again_under(talk, turn, turn);
    }

    /// The same, where that place is under row `of`.
    fn again_under(talk: &mut Talk, of: &str, turn: &str) {
        let (frame, mut out) = (frame(talk), String::new());
        talk.describe(&frame, &mut out);
        let button = out.lines().find_map(|line| line.strip_prefix(&format!("talk-again {of} "))).unwrap();
        let at: Vec<f64> = button.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
        let hit = talk.hit(&frame, at[0] + at[2] / 2., at[1] + at[3] / 2.).unwrap();
        assert_eq!(hit, Hit::Act(Act::Again(Some(turn.into()))));
        assert!(talk.hit(&frame, at[0] - 40., at[1] + at[3] / 2.).is_none(), "the words beside it do nothing");
        talk.press(&hit);
        draw(talk);
    }

    #[test]
    fn a_turn_whose_steps_could_not_be_loaded_says_so_and_they_come_as_one_asks_again() {
        let mut talk = folded();
        turns(&mut talk, "t1");
        let [first] = &asked(&talk)[..] else { panic!("{:?}", asked(&talk)) };
        assert_eq!(stands(&talk, "t1"), None);
        talk.missing.asked.as_mut().unwrap().0.ago(Duration::from_millis(300));
        draw(&mut talk);
        assert_eq!(stands(&talk, "t1").as_deref(), Some("Opening 3 steps"));
        hears_of(&mut talk, first, r#""error":"It cannot be read.""#);
        assert_eq!(stands(&talk, "t1").as_deref(), Some(FAILED));
        // Nobody asks by themself; the other turn is asked for as ever.
        draw(&mut talk);
        assert!(asked(&talk).is_empty());
        turns(&mut talk, "t2");
        let other = asked(&talk).remove(0);
        assert_eq!((other.str("turn"), stands(&talk, "t1").as_deref()), (Some("t2"), Some(FAILED)));
        // Asked for again while that one is on its way, it comes after it.
        again(&mut talk, "t1");
        assert_eq!((asked(&talk).len(), stands(&talk, "t1")), (1, None));
        hears_of(&mut talk, &other, &steps(2, 1..=1, false));
        let page = asked(&talk).remove(0);
        assert_eq!((page.str("turn"), stands(&talk, "t2")), (Some("t1"), None));
        hears_of(&mut talk, &page, r#""error":"It cannot be read.""#);
        again(&mut talk, "t1");
        assert_eq!(stands(&talk, "t1").as_deref(), Some("Opening 3 steps"), "a press is answered at once");
        let page = asked(&talk).remove(0);
        hears_of(&mut talk, &page, &steps(1, 1..=3, false));
        assert_eq!(stands(&talk, "t1"), None);
        assert!(talk.built.as_ref().unwrap().1.rows.iter().any(|row| row.id == "s1-2"));
        // Closed and opened, a turn that could not be loaded is asked for too.
        let mut talk = folded();
        turns(&mut talk, "t1");
        let page = asked(&talk).remove(0);
        hears_of(&mut talk, &page, r#""error":"It cannot be read.""#);
        turns(&mut talk, "t1");
        assert_eq!((stands(&talk, "t1"), asked(&talk).len()), (None, 0));
        turns(&mut talk, "t1");
        assert_eq!(asked(&talk).len(), 1);
    }

    /// The second goes on with the first by itself: they are shown as one.
    #[test]
    fn turns_that_are_shown_as_one_say_so_once_and_come_one_after_the_other() {
        let one = || {
            let mut talk = chat(&[
                r#"{"hello":1,"epoch":"e1","chat":"c","part":{"from":10,"more":false,"left":{"t1":3,"t2":1}}}"#.into(),
                r#"{"n":1,"set":[{"id":"u1","kind":"user","at":10,"text":"Look at it","state":"sent"},{"id":"t1","kind":"turn","at":11,"began":0,"ms":61000,"end":"done"},{"id":"a1","kind":"text","turn":"t1","at":19,"text":"It runs."},{"id":"t2","kind":"turn","at":20,"began":62000,"ms":9000,"end":"done","joins":"t1"},{"id":"a2","kind":"text","turn":"t2","at":29,"text":"It is mended."}]}"#.into(),
                r#"{"n":1,"ready":true}"#.into(),
            ]);
            talk.line = Some(Line::mute());
            turns(&mut talk, "t1");
            talk
        };
        let next = |talk: &Talk, turn: &str| {
            let [page] = &asked(talk)[..] else { panic!("{:?}", asked(talk)) };
            assert_eq!(page.str("turn"), Some(turn));
            page.clone()
        };
        let refused = r#""error":"It cannot be read.""#;
        let mut talk = one();
        let page = next(&talk, "t2");
        hears_of(&mut talk, &page, refused);
        assert_eq!(stands(&talk, "t1").as_deref(), Some(FAILED));
        let page = next(&talk, "t1");
        hears_of(&mut talk, &page, &steps(1, 1..=3, false));
        assert_eq!((stands(&talk, "t1").as_deref(), asked(&talk).len()), (Some(FAILED), 0));
        again(&mut talk, "t1");
        assert_eq!(stands(&talk, "t1").as_deref(), Some("Opening 4 steps"));
        let page = next(&talk, "t2");
        hears_of(&mut talk, &page, &steps(2, 1..=1, false));
        let has = |talk: &Talk, id: &str| talk.built.as_ref().unwrap().1.rows.iter().any(|row| row.id == id);
        assert!(stands(&talk, "t1").is_none() && has(&talk, "s1-1") && has(&talk, "s2-1"));
        // Neither is there: one press has both come, and all the while it says
        // so.
        let mut talk = one();
        for turn in ["t2", "t1"] {
            let page = next(&talk, turn);
            hears_of(&mut talk, &page, refused);
        }
        again(&mut talk, "t1");
        let page = next(&talk, "t2");
        hears_of(&mut talk, &page, &steps(2, 1..=1, false));
        assert_eq!(stands(&talk, "t1").as_deref(), Some("Opening 4 steps"));
        let page = next(&talk, "t1");
        hears_of(&mut talk, &page, &steps(1, 1..=3, false));
        assert!(stands(&talk, "t1").is_none() && has(&talk, "s1-1") && has(&talk, "s2-1"));
    }

    #[test]
    fn steps_that_take_ten_seconds_or_lose_their_line_say_so_and_are_taken_as_they_come() {
        let mut talk = folded();
        turns(&mut talk, "t1");
        let page = asked(&talk).remove(0);
        talk.missing.asked.as_mut().unwrap().0.ago(Duration::from_secs(10));
        assert!(talk.poll() && !talk.poll());
        draw(&mut talk);
        assert_eq!(stands(&talk, "t1").as_deref(), Some(FAILED));
        // A part of it, and then the rest.
        hears_of(&mut talk, &page, &steps(1, 2..=3, true));
        let rest = asked(&talk).remove(0);
        assert_eq!((rest.str("before"), stands(&talk, "t1")), (Some("s1-2"), None));
        // Its line is lost for long: the turn says so until that is back.
        talk.hear(vec![Heard::Lost("The connection to the chat was lost.".into())]);
        draw(&mut talk);
        assert_eq!(stands(&talk, "t1"), None);
        assert_eq!(talk.lost_yet(Instant::now() + Duration::from_secs(60)), Ok(true));
        draw(&mut talk);
        assert_eq!(stands(&talk, "t1").as_deref(), Some(FAILED));
        talk.hear(vec![Heard::Open]);
        draw(&mut talk);
        assert_eq!(stands(&talk, "t1"), None);
        hears_of(&mut talk, &rest, &steps(1, 1..=1, false));
        assert!(stands(&talk, "t1").is_none() && !talk.conv.lacking().contains("t1"));
    }

    /// All of a turn told folded is asked for as one part of it opens, and
    /// each part that stands open says what came of that.
    #[test]
    fn what_followed_a_message_sent_into_a_turn_comes_as_that_is_opened() {
        let turn = r#"{"id":"t","kind":"turn","at":1,"ms":9000,"end":"done","keeps":["x"],"parts":[{"ms":4000,"steps":1},{"from":"m","ms":5000,"steps":6}]},{"id":"m","kind":"user","turn":"t","at":2,"text":"And the phone"},{"id":"x","kind":"text","turn":"t","at":9,"text":"Both."}"#;
        let mut talk = chat(&[r#"{"hello":1,"epoch":"e","chat":"c","part":{"from":1,"more":false,"left":{"t":7}}}"#.into(), format!(r#"{{"n":1,"set":[{turn}]}}"#), r#"{"n":1,"ready":true}"#.into()]);
        talk.line = Some(Line::mute());
        let said = |talk: &mut Talk| talk.rows(700.).rows.iter().map(words).take(4).collect::<Vec<_>>();
        assert!(talk.toggle(&Act::Part("t".into(), "m".into())));
        assert!(talk.missing.wanted.contains("t") && talk.stands_open("t"));
        draw(&mut talk);
        // It says that it comes where that takes long.
        talk.missing.asked.as_mut().unwrap().0.ago(Duration::from_millis(400));
        assert!(talk.turns_stand());
        assert_eq!(said(&mut talk), ["Worked for 9 s · 7 steps", "And the phone", "Continued for 5 s · 6 steps", "Opening 6 steps"]);
        let page = asked(&talk).remove(0);
        hears_of(&mut talk, &page, r#""error":"The conversation could not be read.""#);
        assert_eq!(said(&mut talk)[3], FAILED);
        again_under(&mut talk, "m", "t");
        assert_eq!(said(&mut talk)[3], "Opening 6 steps");
    }

    /// What was left undone stands open as it was stopped, until something
    /// else begins; what its person opened or shut stays as they left it.
    #[test]
    fn the_last_turn_stands_open_where_it_was_stopped_until_another_begins() {
        let ended = |n: usize, end: &str| format!(r#"{{"id":"t{n}","kind":"turn","at":{},"began":0,"ms":9000,"end":"{end}"}},{{"id":"s{n}","kind":"step","turn":"t{n}","at":{},"verb":"read","title":"Read","what":"a.rs","state":"done"}},{{"id":"x{n}","kind":"text","turn":"t{n}","at":{},"text":"So."}}"#, n * 10 + 1, n * 10 + 2, n * 10 + 3);
        let said = |n: usize| format!(r#"{{"id":"u{n}","kind":"user","at":{},"text":"Go","state":"sent"}}"#, n * 10);
        for by_hand in [false, true] {
            let mut talk = chat(&[r#"{"hello":1,"epoch":"e","chat":"c"}"#.into(), format!(r#"{{"n":1,"set":[{},{},{},{}]}}"#, said(1), ended(1, "stopped"), said(2), ended(2, "stopped")), r#"{"n":1,"ready":true}"#.into()]);
            assert_eq!([talk.stands_open("t1"), talk.stands_open("t2")], [false, true]);
            if by_hand {
                talk.toggle(&Act::Turn("t2".into()));
                talk.toggle(&Act::Turn("t2".into()));
            }
            hears(&mut talk, &[format!(r#"{{"n":2,"set":[{},{}]}}"#, said(3), ended(3, "done"))]);
            assert_eq!([talk.stands_open("t2"), talk.stands_open("t3")], [by_hand, false]);
        }
    }
}
