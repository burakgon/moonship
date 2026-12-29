//! Turns an agent begins by itself, as work it had left going came back, are
//! one to the person with the turn that began that work: it has been at it all
//! the while. Which of them belong together, what they come to, and that one
//! which ended still waits for such work is said here, once for every client.

use super::sight::{self, Marks};
use super::{J, Talk};
use crate::chat::drive::claude::tools;
use crate::chat::ran;
use std::time::{Duration, Instant};

/// What a turn is told with that belongs to one above: which is the first of
/// them. And the first of several: what all come to; and what it waits for.
pub(super) const JOINS: &str = "joins";
pub(super) const WHOLE: &str = "whole";
pub(super) const WAITS: &str = "waits";
pub(super) const TOLD: [&str; 3] = [JOINS, WHOLE, WAITS];

/// How long an agent may take to go on once the last of what it waited for has
/// ended: its turn says for so long still that it waits.
const WAKES: Duration = Duration::from_secs(5);
/// The most that is kept in mind of what ended.
const BACK: usize = 64;

#[derive(Debug, Default)]
pub(super) struct Joins {
    /// The work in the background that ended since the last turn began, by its
    /// steps, and whether the agent has begun something since: it was told of
    /// it by then.
    back: Vec<(String, bool)>,
    /// Something is another that tells whether anything is waited for.
    pub stirred: bool,
    /// The turn that says it waits; since when nothing of that goes on; and
    /// whether a turn began since that was looked at, so that it waits no more.
    waits: Option<String>,
    over: Option<Instant>,
    began: bool,
    /// The person went back since the last turn, or had what they said again
    /// as they stopped it: the next word is theirs, whatever a command does
    /// that was left running.
    pub rests: bool,
}

impl Joins {
    /// When a turn that waits for nothing any more has to say so.
    pub fn wake(&self) -> Option<Instant> {
        self.over.map(|at| at + WAKES)
    }

    pub fn tick(&mut self, now: Instant) {
        self.stirred |= self.wake().is_some_and(|at| now >= at);
    }
}

impl Talk {
    /// A turn as it begins: with the first of those it belongs to, where the
    /// agent goes on with them by itself. Where nothing says yet why it did, a
    /// note before it does.
    pub(super) fn joined(&mut self, mut item: J) -> J {
        if item.str("kind") != Some("turn") {
            return item;
        }
        let id = item.str("id").unwrap_or_default().to_owned();
        if self.ids.contains_key(&id) || item.get(JOINS).is_some() {
            return item;
        }
        let at = item.num("at").unwrap_or_default();
        let place = self.entries.partition_point(|entry| entry.at <= at);
        let Some((above, why)) = self.above_turn(place) else { return item };
        let step = match &why {
            Some(why) => why.str("step").map(str::to_owned),
            None => self.work_back(),
        };
        if why.is_none()
            && let Some(step) = &step
        {
            let words = self.item(step).map(|step| tools::ended(&tools::called(&step), step.str("state")));
            if let Some(words) = words {
                self.put(J::obj().with("id", format!("w-{id}")).with("kind", "note").with("at", at - 0.5).with("turn", J::Null).with("tone", "plain").with("text", words).with("of", "why").with("step", step.as_str()));
            }
        }
        // One that was stopped, failed or was lost is over.
        let Some(above) = self.item(&above).filter(|above| above.str("end") == Some("done")) else { return item };
        let first = above.str(JOINS).or(above.str("id")).unwrap_or_default().to_owned();
        let its = |step: &String| self.of_group(self.ids.get(step).and_then(|&index| self.entries[index].turn.as_deref()), &first);
        // A hook of the person's did not let the one above end.
        let held = why.is_some_and(|why| why.str("by") == Some("hook"));
        if held || step.as_ref().is_some_and(|step| its(step) || self.began_by_work(&first)) {
            item.set(JOINS, first);
        }
        item
    }

    /// The turn right above the entry at `place`, where the person said and
    /// did nothing since, and the note between that says why the agent went
    /// on.
    fn above_turn(&self, place: usize) -> Option<(String, Option<J>)> {
        let mut why = None;
        for entry in self.entries[..place].iter().rev() {
            match entry.kind.as_str() {
                "turn" => return Some((entry.id.clone(), why)),
                _ if entry.turn.is_some() => {}
                "note" => {
                    let note = self.item(&entry.id);
                    // Another conversation begins there: what is above is of
                    // the one before, which goes on no more.
                    if note.as_ref().is_some_and(super::begins) {
                        return None;
                    }
                    why = why.or(note.filter(|note| note.str("of") == Some("why")));
                }
                "user" if self.not_said(&entry.id) => {}
                // They wrote, or ran a command of their own.
                "user" | "step" => return None,
                _ => {}
            }
        }
        None
    }

    /// Whether a message has not gone to the agent.
    fn not_said(&self, message: &str) -> bool {
        self.item(message).is_some_and(|item| matches!(item.str("state"), Some("waiting" | "failed")))
    }

    /// The step of the work that came back, of an agent which goes on by
    /// itself and does not say why: what it was not told of yet, the newest
    /// first.
    fn work_back(&self) -> Option<String> {
        // Of these a message may be known only after the turn it began.
        if self.told.flag("follows") || matches!(self.head.str("agent"), Some("codex" | "antigravity" | "pi")) {
            return None;
        }
        let back = &self.joins.back;
        back.iter().rev().find(|(_, told)| !told).or(back.last()).map(|(step, _)| step.clone())
    }

    /// Whether `turn` is the turn `first` or belongs to it.
    pub(super) fn of_group(&self, turn: Option<&str>, first: &str) -> bool {
        turn.is_some_and(|turn| turn == first || self.item(turn).is_some_and(|turn| turn.str(JOINS) == Some(first)))
    }

    /// Whether the agent began the turn `first` by itself as work came back
    /// that was begun before the person wrote last: whatever of that comes
    /// back next belongs to it.
    fn began_by_work(&self, first: &str) -> bool {
        let Some(&head) = self.ids.get(first) else { return false };
        for entry in self.entries[..head].iter().rev() {
            match entry.kind.as_str() {
                "note" if entry.turn.is_none() => {
                    if let Some(why) = self.item(&entry.id).filter(|note| note.str("of") == Some("why")) {
                        return why.get("step").is_some();
                    }
                }
                _ => return false,
            }
        }
        false
    }

    /// The turns that belong together with `turn`, by their places, the first
    /// first.
    pub(super) fn group(&self, turn: &str) -> Vec<usize> {
        let Some(&at) = self.ids.get(turn) else { return Vec::new() };
        let is = |index: &usize| self.entries[*index].kind == "turn";
        let mut all = vec![at];
        if self.marks_of(at).joins {
            for index in (0..at).rev().filter(is) {
                all.push(index);
                if !self.marks_of(index).joins {
                    break;
                }
            }
            all.reverse();
        }
        all.extend((at + 1..self.entries.len()).filter(is).take_while(|index| self.marks_of(*index).joins));
        all
    }

    /// The first turn of those that `turn` belongs to.
    pub(super) fn first_of(&self, turn: &str) -> String {
        self.item(turn).and_then(|item| item.str(JOINS).map(str::to_owned)).filter(|first| self.ids.contains_key(first)).unwrap_or_else(|| turn.to_owned())
    }

    /// An item that was put, which `was` something else to its turn before; and
    /// of a turn, as what it was told.
    pub(super) fn joins_note(&mut self, item: &J, was: Option<Marks>, old: Option<&J>) {
        if item.get("in").is_some() {
            return;
        }
        let id = item.str("id").unwrap_or_default();
        match item.str("kind") {
            Some("turn") => {
                self.joins.stirred = true;
                if was.is_none() {
                    self.joins.back.clear();
                    self.joins.began = true;
                    self.joins.rests = false;
                }
                // What all of them come to is another then.
                let over = |turn: &J| turn.num("ms").filter(|_| turn.get("end").is_some());
                let ends = over(item) != old.and_then(over);
                if let Some(first) = item.str(JOINS).filter(|_| was.is_none() || ends) {
                    self.sight.due.insert(first.to_owned());
                } else if ends && old.is_some_and(|old| old.get("end").is_some()) {
                    self.sight.due.insert(id.to_owned());
                }
            }
            Some("user") => self.joins.stirred = true,
            Some("step") if item.flag("background") => {
                self.joins.stirred = true;
                let goes = item.str("state") == Some("doing");
                if goes || was.is_some_and(|was| was.goes) {
                    self.joins.back.retain(|(step, _)| step != id);
                }
                if !goes && was.is_some_and(|was| was.goes) {
                    if self.joins.back.len() >= BACK {
                        self.joins.back.remove(0);
                    }
                    self.joins.back.push((id.to_owned(), false));
                }
            }
            Some("text" | "thought" | "step") if was.is_none() => self.joins.back.iter_mut().for_each(|(_, told)| *told = true),
            _ => {}
        }
    }

    /// Looks anew at what the last turn waits for, and has the first of those
    /// it belongs to say so.
    pub(super) fn waits_still(&mut self) {
        if !std::mem::take(&mut self.joins.stirred) {
            return;
        }
        let (told, began) = (self.joins.waits.clone(), std::mem::take(&mut self.joins.began));
        match self.goes_on_for() {
            Some((first, Some(waits))) => {
                if let Some(before) = told.filter(|before| *before != first) {
                    self.waits_no_more(&before);
                }
                self.joins.over = None;
                if let Some(turn) = self.item(&first).filter(|turn| turn.get(WAITS) != Some(&waits)) {
                    self.put_made(turn.with(WAITS, waits));
                }
                self.joins.waits = Some(first);
            }
            // The last of it ended just now: the agent goes on in a moment.
            Some((first, None)) if !began && told.as_ref() == Some(&first) && self.joins.over.is_none_or(|at| at.elapsed() < WAKES) => {
                self.joins.over.get_or_insert_with(Instant::now);
            }
            _ => {
                if let Some(before) = told {
                    self.waits_no_more(&before);
                }
            }
        }
    }

    /// Whether the last turn is over and what it left running goes on, which
    /// its agent goes on with once that ends.
    pub fn goes_on_after(&self) -> bool {
        self.joins.waits.is_some()
    }

    fn waits_no_more(&mut self, turn: &str) {
        (self.joins.waits, self.joins.over) = (None, None);
        if let Some(mut turn) = self.item(turn)
            && turn.remove(WAITS).is_some()
        {
            self.put_made(turn);
        }
    }

    /// A turn that said it waits as the program before this one ended: what it
    /// waited for went with that.
    pub(super) fn waited(&self) -> Option<J> {
        let last = self.entries.iter().rev().find(|entry| entry.kind == "turn")?;
        let mut turn = self.item(&self.first_of(&last.id))?;
        turn.remove(WAITS).is_some().then_some(turn)
    }

    /// The first of the turns the last one belongs to, where that is done and
    /// the person said nothing since, and what of theirs goes on that the
    /// agent goes on with once it ends.
    fn goes_on_for(&self) -> Option<(String, Option<J>)> {
        if self.running.is_some() {
            return None;
        }
        let (last, _) = self.above_turn(self.entries.len())?;
        let turn = self.item(&last).filter(|turn| turn.str("end") == Some("done"))?;
        let first = self.first_of(&last);
        let any = self.began_by_work(&first);
        let folder = self.head.str("folder").unwrap_or_default();
        let (mut agents, mut commands) = (0u64, 0u64);
        for step in self.now.at_work().filter_map(|step| self.memory(step)) {
            let its = step.flag("background") && step.get("in").is_none() && step.str("state") == Some("doing") && (any || self.of_group(step.str("turn"), &first));
            match step.str("verb") {
                Some("agent") if its => agents += 1,
                // A server left running is no word to come, nor is what looks
                // anew at every change; and none is waited for by one whose
                // person went back (0.55).
                Some("run") if its && !self.joins.rests && ran::ends_by_itself(step, folder) => commands += 1,
                _ => {}
            }
        }
        if agents + commands == 0 {
            return Some((first, None));
        }
        let mut waits = J::obj();
        if agents > 0 {
            waits.set("agents", agents);
        }
        if commands > 0 {
            waits.set("commands", commands);
        }
        if let Some((began, ms)) = turn.num("began").zip(turn.num("ms")) {
            waits.set("since", began + ms);
        }
        Some((first, Some(waits)))
    }

    /// Counts anew what is said of turns that belong together: on each which
    /// of its words stay in sight of all, and on the first what they come to.
    pub(super) fn counts_together(&mut self, all: &[usize]) {
        let ids: Vec<String> = all.iter().map(|&index| self.entries[index].id.clone()).collect();
        let turns: Vec<J> = ids.iter().filter_map(|id| self.item(id)).collect();
        // One that runs says nothing of itself yet.
        let ended: Vec<&J> = turns.iter().filter(|turn| turn.get("end").is_some()).collect();
        let Some((first, last)) = ended.first().zip(ended.last()) else { return };
        let began = first.num("began").filter(|began| *began > 0.0);
        let over = last.num("began").zip(last.num("ms")).map(|(began, ms)| began + ms);
        let own: Vec<Vec<(usize, Marks)>> = ended.iter().map(|turn| self.own_of(turn.str("id").unwrap_or_default())).collect();
        // What it began may have ended later still, with no word of the
        // agent's to it.
        let until = self.said_after(all[all.len() - 1]);
        let last_back = own.iter().flatten().filter_map(|(_, marks)| marks.back).filter(|back| until.is_none_or(|until| *back < until)).fold(None, |most: Option<f64>, back| Some(most.map_or(back, |most| most.max(back))));
        let over = match (over, last_back) {
            (Some(over), Some(back)) if back > over + 1000.0 => Some(back),
            _ => over,
        };
        let longer = |turn: &J| over.zip(began).is_some_and(|(over, began)| over - began > turn.num("ms").unwrap_or(f64::INFINITY) + 1.0);
        let mut told: Vec<J> = ended.iter().map(|turn| self.counted((*turn).clone())).collect();
        if turns.len() > 1 || longer(first) {
            let mut row: Vec<(usize, Marks)> = Vec::new();
            for own in &own {
                if !row.is_empty() {
                    row.push((usize::MAX, Marks::woke()));
                }
                row.extend(own);
            }
            let sums = self.sums(&row, began, over);
            for turn in &mut told {
                let own = turn.str("id").map(str::to_owned);
                let keeps = sums.keeps.iter().map(|&index| &self.entries[index]).filter(|entry| entry.turn == own).map(|entry| J::from(entry.id.as_str())).collect();
                turn.set(sight::KEEPS, J::Arr(keeps));
            }
            let mut whole = J::obj().with("turns", turns.len());
            if let Some((began, over)) = began.zip(over) {
                whole.set("ms", (over - began).max(0.0));
            }
            sums.tell(&mut whole);
            told[0].set(WHOLE, whole);
        } else {
            told[0].remove(WHOLE);
        }
        let changed: Vec<J> = told.into_iter().zip(&ended).filter(|(told, was)| told != **was).map(|(told, _)| told).collect();
        for turn in changed {
            self.put_made(turn);
        }
    }

    /// When the person wrote, or another turn began, after the turn at
    /// `index`: what ended from then on is not waited for by it.
    fn said_after(&self, index: usize) -> Option<f64> {
        let own = Some(self.entries[index].id.as_str());
        let next = self.entries[index + 1..].iter().find(|entry| entry.kind == "turn" || entry.turn.is_none() && entry.kind == "user" && entry.turn.as_deref() != own)?;
        let next = self.item(&next.id)?;
        next.num("began").or_else(|| next.num("when"))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Tried, request, talk};
    use super::*;

    /// A conversation in which turn `t1` runs, begun by a message at
    /// 1,000,000.
    fn runs(name: &str) -> Tried {
        let mut t = talk(name);
        t.head.set("agent", "claude");
        t.head.set("folder", "/tmp/orbit");
        t.put(request(r#"{"id":"u1","kind":"user","text":"Look at both","state":"sent","when":1000000}"#));
        begins(&mut t, "t1", 1_000_000);
        t
    }

    fn begins(t: &mut Tried, id: &str, began: u64) {
        t.put(request(&format!(r#"{{"id":"{id}","kind":"turn","began":{began}}}"#)));
    }

    /// Work in the background, or what became of it.
    fn work(t: &mut Tried, turn: &str, id: &str, verb: &str, what: &str, state: &str, ms: u64) {
        let ms = if ms > 0 { format!(r#","ms":{ms}"#) } else { String::new() };
        t.put(request(&format!(r#"{{"id":"{id}","turn":"{turn}","kind":"step","verb":"{verb}","title":"At it","what":"{what}","state":"{state}","background":true,"began":1001000{ms}}}"#)));
    }

    /// Words, and the end of their turn after them.
    fn ends(t: &mut Tried, turn: &str, words: &str, ms: u64) {
        t.put(J::obj().with("kind", "text").with("id", format!("w{turn}")).with("turn", turn).with("text", words));
        let began = t.item(turn).unwrap().num("began").unwrap();
        t.put(request(&format!(r#"{{"id":"{turn}","kind":"turn","began":{began},"end":"done","ms":{ms}}}"#)));
        t.take_out();
    }

    /// What a turn is told with of those it belongs together with.
    fn told(t: &Tried, turn: &str) -> String {
        let turn = t.item(turn).unwrap();
        TOLD.iter().chain([&sight::KEEPS]).filter_map(|key| turn.get(key).map(|told| format!("{key} {}", told.text()))).collect::<Vec<_>>().join(" · ")
    }

    fn why(t: &Tried, turn: &str) -> String {
        let place = t.entries.iter().position(|entry| entry.id == turn).unwrap();
        t.item(&t.entries[place - 1].id).filter(|item| item.str("of") == Some("why")).map(|note| format!("{} {}", note.str("text").unwrap(), note.str("step").unwrap_or("-"))).unwrap_or_default()
    }

    #[test]
    fn a_turn_that_ended_waits_for_what_it_began_and_what_the_agent_goes_on_with_belongs_to_it() {
        let mut t = runs("waits");
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        work(&mut t, "t1", "a2", "agent", "Look at the \\\"parser\\\"", "doing", 0);
        // A server left running is no word to come; a test is.
        work(&mut t, "t1", "s1", "run", "npm run dev", "doing", 0);
        work(&mut t, "t1", "s2", "run", "cargo test", "doing", 0);
        t.take_out();
        assert_eq!(told(&t, "t1"), "", "it runs");
        ends(&mut t, "t1", "Both are at it.", 9000);
        assert_eq!(told(&t, "t1"), r#"waits {"agents":2,"commands":1,"since":1009000} · keeps ["wt1"]"#);
        work(&mut t, "t1", "s2", "run", "cargo test", "done", 9000);
        t.take_out();
        assert!(told(&t, "t1").starts_with(r#"waits {"agents":2,"since":1009000}"#));
        // One of them came back.
        work(&mut t, "t1", "a1", "agent", "Survey", "done", 20_000);
        begins(&mut t, "t2", 1_022_000);
        t.take_out();
        assert_eq!((told(&t, "t2").as_str(), why(&t, "t2").as_str()), (r#"joins "t1""#, "“Survey” ended. a1"));
        assert_eq!(told(&t, "t1"), r#"whole {"turns":2,"ms":21000,"steps":4} · keeps ["wt1"]"#);
        ends(&mut t, "t2", "The survey is here.", 3000);
        // A word before the next stays no longer than that one is not there.
        assert_eq!(told(&t, "t1"), r#"whole {"turns":2,"ms":25000,"steps":4} · waits {"agents":1,"since":1025000} · keeps []"#);
        assert_eq!(told(&t, "t2"), r#"joins "t1" · keeps ["wt2"]"#);
        work(&mut t, "t1", "a2", "agent", "Look at the \\\"parser\\\"", "failed", 60_000);
        t.take_out();
        assert!(told(&t, "t1").contains(r#"waits {"agents":1,"#), "it goes on in a moment");
        begins(&mut t, "t3", 1_062_000);
        t.put(request(r#"{"id":"s3","turn":"t3","kind":"step","verb":"run","title":"Ran","what":"make","state":"failed","exit":2}"#));
        ends(&mut t, "t3", "All is well.", 4000);
        assert_eq!(told(&t, "t1"), r#"whole {"turns":3,"ms":66000,"steps":5,"failed":2} · keeps []"#);
        assert_eq!((told(&t, "t3").as_str(), why(&t, "t3").as_str()), (r#"joins "t1" · keeps ["wt3"]"#, "“Look at the \"parser\"” failed. a2"));
        // Told once more by its driver each says so still.
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000000,"end":"done","ms":9000}"#));
        t.put(request(r#"{"id":"t3","kind":"turn","began":1062000,"end":"done","ms":5000}"#));
        t.take_out();
        assert_eq!(told(&t, "t1"), r#"whole {"turns":3,"ms":67000,"steps":5,"failed":2} · keeps []"#);
        assert_eq!(told(&t, "t3"), r#"joins "t1" · keeps ["wt3"]"#);
    }

    /// The next word is theirs then, whatever a command does that was left
    /// running. Agents that work are at work still.
    #[test]
    fn no_command_is_waited_for_once_the_person_went_back_until_the_next_turn() {
        let mut t = runs("rests");
        work(&mut t, "t1", "s1", "run", "cargo test", "doing", 0);
        ends(&mut t, "t1", "The tests run.", 9000);
        let waits = |t: &Tried| (t.left_running(), told(t, "t1").contains(WAITS));
        assert_eq!(waits(&t), (1, true));
        // Something was typed that began no turn after all.
        t.put(request(r#"{"id":"typed-1","kind":"user","text":"/status","state":"sent","when":1010000}"#));
        begins(&mut t, "t-1", 1_010_000);
        t.remove(&["typed-1".into(), "t-1".into()]);
        t.take_out();
        assert_eq!(waits(&t), (1, true));
        // They wrote, stopped it, and went back to before that.
        let writes = |t: &mut Tried, end: &str| {
            t.put(request(r#"{"id":"u2","kind":"user","text":"And the phone?","state":"sent","when":1020000}"#));
            begins(t, "t2", 1_020_000);
            t.put(request(&format!(r#"{{"id":"t2","kind":"turn","began":1020000,"end":"{end}","ms":7000}}"#)));
            t.take_out();
        };
        writes(&mut t, "stopped");
        t.remove(&["u2".into(), "t2".into()]);
        t.take_out();
        assert_eq!(waits(&t), (0, false));
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        t.take_out();
        assert!(told(&t, "t1").starts_with(r#"waits {"agents":1,"since""#), "{}", told(&t, "t1"));
        // What they say next has the agent wait again, as ever.
        writes(&mut t, "done");
        assert_eq!(waits(&t), (1, false));
    }

    /// Such are left running all day: the turn is over.
    #[test]
    fn a_turn_waits_for_no_watcher_and_no_server_that_was_built_first() {
        let table = [
            ("npx tsc --watch", false),
            ("tsc -w", false),
            ("pnpm exec vue-tsc --noEmit -w", false),
            ("npm run test:watch", false),
            ("npm run build:watch", false),
            ("make watch-tests", false),
            ("npm test -- --watch", false),
            ("npx jest --watchAll", false),
            ("npx vitest watch", false),
            ("npx playwright test --ui", false),
            ("vite build --watch", false),
            ("./gradlew test --continuous", false),
            ("npm run build && npm start", false),
            ("cargo build && ./target/debug/server", false),
            ("cargo build --release && cargo run --release > server.log 2>&1", false),
            ("npm run build && npx vite preview", false),
            ("(cd web && npm run build && node dist/server.js) 2>&1 | tee log", false),
            ("npm run dev", false),
            ("npm test", true),
            ("npm test -- --watch=false", true),
            ("npx jest --watchAll=false -w 4", true),
            ("npx jest src/watch.test.ts", true),
            ("cargo test > log 2>&1; echo $?", true),
            ("(cd web && npm run build && npm test) 2>&1 | tail -5", true),
            ("npm start & sleep 2 && npm test", true),
            ("cargo build --release", true),
            ("npm test 2>&1 | ./tools/colours", true),
        ];
        for (n, (line, waits)) in table.into_iter().enumerate() {
            let mut t = runs(&format!("watch-{n}"));
            work(&mut t, "t1", "s1", "run", line, "doing", 0);
            ends(&mut t, "t1", "It runs.", 14_000);
            // The computer is kept awake for as long.
            assert_eq!((told(&t, "t1").contains(WAITS), t.goes_on_after()), (waits, waits), "{line}");
        }
    }

    #[test]
    fn a_message_of_the_persons_ends_it_and_what_comes_back_later_is_one_by_itself() {
        let mut t = runs("ends");
        for agent in ["a1", "a2", "a3"] {
            work(&mut t, "t1", agent, "agent", agent, "doing", 0);
        }
        ends(&mut t, "t1", "Three are at it.", 9000);
        t.put(request(r#"{"id":"u2","kind":"user","text":"How far are they?","state":"sent","when":1030000}"#));
        t.take_out();
        assert_eq!(told(&t, "t1"), r#"keeps ["wt1"]"#);
        begins(&mut t, "t2", 1_030_000);
        ends(&mut t, "t2", "They read still.", 2000);
        // What it is asked is not what they were begun for.
        assert_eq!((told(&t, "t2").as_str(), why(&t, "t2").as_str()), (r#"keeps ["wt2"]"#, ""));
        work(&mut t, "t1", "a1", "agent", "a1", "done", 40_000);
        begins(&mut t, "t3", 1_042_000);
        ends(&mut t, "t3", "The first is here.", 1000);
        // It belongs to none, and the others come back to it.
        assert_eq!((told(&t, "t3").as_str(), why(&t, "t3").as_str()), (r#"waits {"agents":2,"since":1043000} · keeps ["wt3"]"#, "“a1” ended. a1"));
        work(&mut t, "t1", "a2", "agent", "a2", "done", 50_000);
        begins(&mut t, "t4", 1_052_000);
        ends(&mut t, "t4", "And the second.", 1000);
        assert_eq!((told(&t, "t3").as_str(), told(&t, "t4").as_str()), (r#"whole {"turns":2,"ms":11000,"steps":0} · waits {"agents":1,"since":1053000} · keeps []"#, r#"joins "t3" · keeps ["wt4"]"#));
        assert_eq!(told(&t, "t1"), r#"keeps ["wt1"]"#);
        // They stop it, and it goes on all the same: that is another.
        begins(&mut t, "t5", 1_060_000);
        t.put(request(r#"{"id":"t5","kind":"turn","began":1060000,"end":"stopped","ms":1000}"#));
        work(&mut t, "t1", "a3", "agent", "a3", "done", 70_000);
        begins(&mut t, "t6", 1_072_000);
        assert_eq!((told(&t, "t5"), told(&t, "t6")), (r#"keeps []"#.into(), String::new()));
    }

    /// As “/clear” in the Terminal does it, with work left going.
    #[test]
    fn a_new_conversation_ends_it_and_what_comes_back_there_is_of_none_above() {
        let mut t = runs("anew");
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        ends(&mut t, "t1", "It is at it.", 9000);
        assert_eq!(told(&t, "t1"), r#"waits {"agents":1,"since":1009000} · keeps ["wt1"]"#);
        t.put(request(r#"{"id":"n1","kind":"note","tone":"plain","of":"new","text":"A new conversation began in the Terminal.","when":1030000}"#));
        // Whatever stirs next: the one above waits for nothing any more.
        work(&mut t, "t1", "a1", "agent", "Survey", "done", 40_000);
        t.take_out();
        assert!(!told(&t, "t1").contains(WAITS), "{}", told(&t, "t1"));
        begins(&mut t, "t2", 1_042_000);
        ends(&mut t, "t2", "The survey is here.", 1000);
        assert!(!told(&t, "t2").contains(JOINS), "{}", told(&t, "t2"));
        assert!(told(&t, "t1").starts_with(r#"whole {"turns":1,"#), "{}", told(&t, "t1"));
    }

    #[test]
    fn a_turn_of_a_chat_that_follows_joins_by_what_its_driver_says_set_it_going() {
        let mut t = runs("follows");
        t.told.set("follows", true);
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        ends(&mut t, "t1", "It is at it.", 9000);
        let mut goes_on = |n: usize, note: &str| {
            let turn = format!("t{n}");
            if !note.is_empty() {
                t.put(request(&format!(r#"{{"id":"w-{turn}","kind":"note","tone":"plain","text":"Why","of":"why"{note}}}"#)));
            }
            begins(&mut t, &turn, 1_000_000 + 10_000 * n as u64);
            ends(&mut t, &turn, "Yes.", 1000);
            t.item(&turn).unwrap().str(JOINS).map(str::to_owned)
        };
        let joins = |first: &str| Some(first.to_owned());
        assert_eq!(goes_on(2, r#","step":"a1""#), joins("t1"));
        assert_eq!(goes_on(3, r#","by":"hook""#), joins("t1"));
        // The news of a monitor, the end of a limit, another session's
        // message; and where nobody knows why.
        assert_eq!(goes_on(4, ""), None);
        assert_eq!(goes_on(5, r#","step":"a1""#), None, "of one long before");
        assert_eq!(goes_on(6, r#","step":"a1""#), joins("t5"));
        assert_eq!(goes_on(7, r#","step":"unknown""#), joins("t5"));
        assert_eq!(goes_on(8, r#","more":"nothing""#), None);
        assert_eq!(goes_on(9, r#","step":"unknown""#), None);
    }

    #[test]
    fn where_the_agent_does_not_go_on_a_turn_says_so_and_how_long_its_work_took() {
        let mut t = runs("over");
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        ends(&mut t, "t1", "It is at it.", 9000);
        work(&mut t, "t1", "a1", "agent", "Survey", "stopped", 29_000);
        t.take_out();
        assert!(told(&t, "t1").contains("waits"));
        let due = t.joins.wake().unwrap();
        assert!(t.wake().is_some_and(|at| at <= due));
        t.joins.over = Instant::now().checked_sub(WAKES);
        t.tick(Instant::now());
        t.take_out();
        assert_eq!(told(&t, "t1"), r#"whole {"turns":1,"ms":30000,"steps":1} · keeps ["wt1"]"#);
        assert!(t.joins.wake().is_none());
        // What ended after the person wrote took none of its time.
        let mut t = runs("over-late");
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        ends(&mut t, "t1", "It is at it.", 9000);
        t.put(request(r#"{"id":"u2","kind":"user","text":"And?","state":"sent","when":1020000}"#));
        begins(&mut t, "t2", 1_020_000);
        work(&mut t, "t1", "a1", "agent", "Survey", "done", 29_000);
        t.take_out();
        assert_eq!(told(&t, "t1"), r#"keeps ["wt1"]"#);
    }

    #[test]
    fn an_answer_stays_before_the_agent_goes_on_and_a_failure_put_right_later_is_none() {
        const ANSWER: &str = "The parser read each file twice. It now keeps what it read, so that opening a project of 4,000 files takes 0.3 seconds where it took 2.";
        let mut t = runs("answers");
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        t.put(request(r#"{"id":"s1","turn":"t1","kind":"step","verb":"run","title":"Ran","what":"make check","state":"failed","exit":1}"#));
        ends(&mut t, "t1", ANSWER, 9000);
        work(&mut t, "t1", "a1", "agent", "Survey", "done", 20_000);
        begins(&mut t, "t2", 1_022_000);
        t.put(request(r#"{"id":"s2","turn":"t2","kind":"step","verb":"run","title":"Ran","what":"make check","state":"done","exit":0}"#));
        ends(&mut t, "t2", "The survey agrees.", 1000);
        assert_eq!(told(&t, "t1"), r#"whole {"turns":2,"ms":23000,"steps":3} · keeps ["wt1"]"#);
        assert_eq!(t.item("s1").unwrap().str("mended"), Some("s2"));
        // The one that began all of it goes: so does what they came to.
        t.remove(&["t2".to_owned()]);
        t.take_out();
        assert_eq!(told(&t, "t1"), r#"whole {"turns":1,"ms":21000,"steps":2,"failed":1} · keeps ["wt1"]"#);
        assert_eq!(t.item("s1").unwrap().get("mended"), None);
    }

    #[test]
    fn a_client_that_folds_is_told_of_all_that_belongs_together_back_to_the_first() {
        let mut t = runs("folds");
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        for step in 1..=12 {
            t.put(request(&format!(r#"{{"id":"r{step}","turn":"t1","kind":"step","verb":"read","title":"Read","what":"src/{step}.rs","state":"done"}}"#)));
        }
        ends(&mut t, "t1", "It is at it.", 9000);
        work(&mut t, "t1", "a1", "agent", "Survey", "done", 20_000);
        begins(&mut t, "t2", 1_022_000);
        ends(&mut t, "t2", "The survey is here.", 1000);
        let ids = |page: J| page.arr("items").iter().map(|item| item.str("id").unwrap().to_owned()).collect::<Vec<_>>();
        let page = |request: J| t.page(&request).unwrap();
        // However few it asks for, and what was said meanwhile is not told.
        assert_eq!(ids(page(J::obj().with("count", 1u64).with("folded", true))), ["u1", "t1", "w-t2", "t2", "wt2"]);
        assert_eq!(ids(page(J::obj().with("turn", "t2").with("count", 200u64))), ["t2", "wt2"]);
        let all = ids(page(J::obj().with("turn", "t2").with("group", true).with("count", 200u64)));
        assert_eq!((all.len(), all[0].as_str(), &all[14..]), (18, "t1", &["wt1", "w-t2", "t2", "wt2"].map(str::to_owned)[..]));
        // One that does not fold gets the first with any of them.
        let set: Vec<String> = t.hello(None, 1, true, false).iter().map(|line| J::parse(line).unwrap()).flat_map(|line| line.arr("set").iter().map(|item| item.str("id").unwrap().to_owned()).collect::<Vec<_>>()).collect();
        assert_eq!(set, ["t1", "t2", "wt2"]);
    }

    #[test]
    fn a_turn_that_waited_as_its_program_ended_waits_no_more() {
        let mut t = runs("reopened");
        work(&mut t, "t1", "a1", "agent", "Survey", "doing", 0);
        ends(&mut t, "t1", "It is at it.", 9000);
        assert!(told(&t, "t1").contains("waits"));
        let turn = t.waited().unwrap();
        assert!(turn.get(WAITS).is_none() && turn.get(sight::KEEPS).is_some());
    }
}
