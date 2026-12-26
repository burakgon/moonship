//! Finished turns told folded, to a client that asks for it: what it shows
//! of one, and all of it once the person opens it. A turn may hold hundreds
//! of steps, and told one after the other they would stand between the
//! person and what was said before them.

use super::{J, PAGE_BYTES, PAGE_MAX, Talk, wire};
use std::collections::{HashMap, HashSet};

/// In a sub-agent's step.
const INSIDE: u8 = 1;
/// In sight of its turn also while that is folded.
const STAYS: u8 = 2;
/// Goes on: a turn that runs, a step at work.
const GOES: u8 = 4;
/// A turn with fewer than these to leave out is told whole: there is
/// nothing to win.
const FEW: usize = 8;

/// What `item` is to its turn, for that to be told folded without reading it
/// again. What a client may show is told, whichever it is: of the steps those
/// that go on, went wrong, have pictures or may tell of a pull request.
pub(super) fn marks(item: &J) -> u8 {
    let says = |key: &str| item.str(key).unwrap_or_default();
    let inside = item.str("in").is_some();
    let goes = if says("kind") == "turn" { item.get("end").is_none() } else { says("state") == "doing" || item.flag("open") };
    let wrong = || matches!(says("state"), "failed" | "stopped" | "refused") || item.num("exit").is_some_and(|exit| exit != 0.0);
    let stays = match says("kind") {
        "text" => false,
        "thought" => goes && !inside,
        "step" => !item.arr("pictures").is_empty() || !inside && (goes || wrong() || says("out").contains("/pull/")),
        _ => !inside,
    };
    (u8::from(inside) * INSIDE) | (u8::from(stays) * STAYS) | (u8::from(goes) * GOES)
}

/// How a turn is told.
enum Fold {
    /// Item by item: it runs, or nothing is known of it.
    Runs,
    /// All of it, though it ended.
    Whole,
    /// Only these entries of it, and how many steps it has in all.
    Folded(HashSet<usize>, usize),
}

/// What a client is told of the entries up to a place.
pub(super) struct Part {
    /// The entries, in their order.
    pub wanted: Vec<usize>,
    /// Where the part begins that is told without a gap.
    pub start: usize,
    /// The turns something was left out of, each with the number of its
    /// steps.
    pub left: J,
}

impl Talk {
    fn marks_of(&self, index: usize) -> u8 {
        let entry = &self.entries[index];
        if let Some(item) = &entry.item {
            return marks(item);
        }
        entry.marks.get().unwrap_or_else(|| {
            let read = entry.place.and_then(|place| self.journal.read(place)).map_or(0, |item| marks(&item));
            entry.marks.set(Some(read));
            read
        })
    }

    /// How the turn `id` is told, of which `inside` are the entries.
    fn fold(&self, id: &str, inside: &[usize]) -> Fold {
        if self.ids.get(id).is_none_or(|&head| self.marks_of(head) & GOES != 0) {
            return Fold::Runs;
        }
        let mut stays = HashSet::new();
        // What was said into it is answered by the words that come next.
        let (mut asked, mut last, mut steps) = (false, None, 0);
        // Of a sub-agent that works on, all it did.
        let mut going = HashSet::new();
        for &index in inside {
            let (entry, marks) = (&self.entries[index], self.marks_of(index));
            if marks & STAYS != 0 {
                stays.insert(index);
            }
            if marks & INSIDE != 0 {
                if !going.is_empty() && self.item(&entry.id).is_some_and(|item| item.str("in").is_some_and(|step| going.contains(step))) {
                    stays.insert(index);
                    going.insert(entry.id.clone());
                }
                continue;
            }
            match entry.kind.as_str() {
                "step" => {
                    steps += 1;
                    if marks & GOES != 0 {
                        going.insert(entry.id.clone());
                    }
                }
                "user" => asked = true,
                "text" => {
                    if std::mem::take(&mut asked) {
                        stays.insert(index);
                    }
                    last = Some(index);
                }
                _ => {}
            }
        }
        stays.extend(last);
        if inside.len() - stays.len() < FEW { Fold::Whole } else { Fold::Folded(stays, steps) }
    }

    /// The entries before `end` for a client that folds finished turns:
    /// about `count`, and back to where the turn begins that they end in.
    pub(super) fn shown_before(&self, end: usize, count: usize) -> Part {
        let mut turns: HashMap<&str, Vec<usize>> = HashMap::new();
        for (index, entry) in self.entries.iter().enumerate() {
            if let Some(turn) = entry.turn.as_deref() {
                turns.entry(turn).or_default().push(index);
            }
        }
        let mut known: HashMap<&str, Fold> = HashMap::new();
        let (mut wanted, mut left, mut start) = (Vec::new(), J::obj(), end);
        // The finished turn whose beginning is still to come.
        let mut within: Option<&str> = None;
        while start > 0 {
            let entry = &self.entries[start - 1];
            let head = entry.kind == "turn";
            let turn = if head { Some(entry.id.as_str()) } else { entry.turn.as_deref() };
            // The message that began a turn stands right before it.
            let begins = turn.is_none() && matches!(entry.kind.as_str(), "user" | "note");
            if wanted.len() >= PAGE_MAX.max(count) || wanted.len() >= count && within.is_none() && !begins {
                break;
            }
            start -= 1;
            let Some(turn) = turn else {
                wanted.push(start);
                continue;
            };
            let fold = known.entry(turn).or_insert_with(|| {
                let fold = self.fold(turn, turns.get(turn).map_or(&[], Vec::as_slice));
                if let Fold::Folded(_, steps) = &fold {
                    left.set(turn, *steps as u64);
                }
                fold
            });
            if head || !matches!(fold, Fold::Folded(stays, _) if !stays.contains(&start)) {
                wanted.push(start);
            }
            if head {
                within = within.filter(|within| *within != turn);
            } else if !matches!(fold, Fold::Runs) && self.marks_of(start) & INSIDE == 0 {
                within = Some(turn);
            }
        }
        wanted.reverse();
        Part { wanted, start, left }
    }

    /// The items at `wanted` that one answer has room for, the last of them
    /// kept, and how many of the first are left out.
    pub(super) fn fitting(&self, wanted: &[usize]) -> (Vec<J>, usize) {
        let (mut items, mut bytes, mut out) = (Vec::new(), 0, 0);
        for (n, &index) in wanted.iter().enumerate().rev() {
            let Some(item) = self.item(&self.entries[index].id).map(|item| wire(&item)) else { continue };
            let size = item.text().len();
            if !items.is_empty() && bytes + size > PAGE_BYTES {
                out = n + 1;
                break;
            }
            bytes += size;
            items.push(item);
        }
        items.reverse();
        (items, out)
    }

    /// A page for a client that folds finished turns, with the turns its
    /// items came in where those began before it.
    pub(super) fn folded_page(&self, end: usize, count: usize) -> J {
        let Part { wanted, mut start, left } = self.shown_before(end, count);
        let (mut items, out) = self.fitting(&wanted);
        if out > 0 {
            start = wanted[out];
        }
        let mut before = self.around(&wanted[out..]);
        before.retain(|&index| index < start);
        before.sort_unstable();
        before.dedup();
        items.splice(0..0, self.fitting(&before).0);
        J::obj().with("items", J::Arr(items)).with("more", start > 0).with("part", self.part_told(start, left))
    }

    /// The part that is told without a gap from the entry at `start` on, as a
    /// client is told of it.
    pub(super) fn part_told(&self, start: usize, left: J) -> J {
        let from = self.entries.get(start).map_or(0.0, |entry| entry.at);
        J::obj().with("from", from).with("more", start > 0).with("left", left)
    }

    /// All of one turn, or what of it stands before `end`: the last of it
    /// that one answer has room for, and whether more is before that.
    pub(super) fn whole_turn(&self, turn: &str, end: usize, count: usize) -> Result<J, String> {
        if !self.ids.get(turn).is_some_and(|&head| self.entries[head].kind == "turn") {
            return Err("There is no such turn.".into());
        }
        let all = self.entries[..end].iter().enumerate();
        let all: Vec<usize> = all.filter(|(_, entry)| entry.id == turn || entry.turn.as_deref() == Some(turn)).map(|(index, _)| index).collect();
        let from = all.len().saturating_sub(count.max(1));
        let (items, out) = self.fitting(&all[from..]);
        Ok(J::obj().with("items", J::Arr(items)).with("more", from + out > 0))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Tried, request, talk};
    use super::*;

    /// A conversation of finished turns with twenty steps each, and one that
    /// runs, in which the first of its steps goes on by itself.
    fn long(name: &str, turns: usize) -> Tried {
        let mut t = talk(name);
        for turn in 1..=turns {
            let ends = if turn < turns { r#","end":"done","ms":5000"# } else { "" };
            t.put(request(&format!(r#"{{"id":"u{turn}","kind":"user","text":"Ask {turn}","state":"sent"}}"#)));
            t.put(request(&format!(r#"{{"id":"t{turn}","kind":"turn","began":1{ends}}}"#)));
            t.put(request(&format!(r#"{{"id":"a{turn}","kind":"text","text":"I begin.","turn":"t{turn}"}}"#)));
            for step in 1..=20 {
                let more = match (turn, step) {
                    (_, 1) => r#""state":"doing","background":true"#,
                    (_, 5) => r#""state":"done","exit":1"#,
                    (_, 9) => r#""state":"done","pictures":[{"type":"image/png","w":4,"h":4}]"#,
                    _ => r#""state":"done","exit":0"#,
                };
                t.put(request(&format!(r#"{{"id":"s{turn}-{step}","kind":"step","verb":"run","title":"Ran","what":"make","turn":"t{turn}",{more}}}"#)));
            }
            t.put(request(&format!(r#"{{"id":"m{turn}","kind":"user","text":"And this?","state":"sent","turn":"t{turn}"}}"#)));
            t.put(request(&format!(r#"{{"id":"b{turn}","kind":"text","text":"That, too.","turn":"t{turn}"}}"#)));
            t.put(request(&format!(r#"{{"id":"c{turn}","kind":"text","text":"More.","turn":"t{turn}"}}"#)));
            t.put(request(&format!(r#"{{"id":"d{turn}","kind":"text","text":"Done {turn}.","turn":"t{turn}"}}"#)));
        }
        t
    }

    fn ids(answer: &J) -> Vec<String> {
        answer.arr("items").iter().map(|item| item.str("id").unwrap().to_owned()).collect()
    }

    #[test]
    fn a_page_tells_of_finished_turns_what_they_show_folded_and_how_much_is_left_out() {
        let t = long("folded", 3);
        let page = |request: J| t.page(&request).unwrap();
        let folded = |before: &str, count: u64| page(J::obj().with("before", before).with("count", count).with("folded", true));
        let shows = |turn: usize| ["u", "t", "s1", "s5", "s9", "m", "b", "d"].map(|name| if name.len() > 1 { format!("s{turn}-{}", &name[1..]) } else { format!("{name}{turn}") });
        // However few were asked for, it goes back to where the turn began,
        // with the message that began it.
        let told = folded("u3", 2);
        assert_eq!(ids(&told), shows(2));
        assert_eq!(told.get("part").unwrap().text(), r#"{"from":28,"more":true,"left":{"t2":20}}"#);
        let told = folded("u3", 9);
        assert_eq!(ids(&told), [shows(1), shows(2)].concat());
        assert_eq!((told.flag("more"), told.get("part").unwrap().text().as_str()), (false, r#"{"from":1,"more":false,"left":{"t2":20,"t1":20}}"#));
        // The one that runs is told item by item, as before.
        let told = page(J::obj().with("count", 5u64).with("folded", true));
        assert_eq!((ids(&told), told.get("part").unwrap().get("left").unwrap().text()), (["t3", "s3-20", "m3", "b3", "c3", "d3"].map(str::to_owned).to_vec(), "{}".into()));
        assert_eq!(ids(&page(J::obj().with("before", "u3").with("count", 3u64))), ["b2", "c2", "d2"]);
        // All of one, in as many answers as it takes.
        let whole = page(J::obj().with("turn", "t1").with("count", 200u64));
        assert_eq!((ids(&whole).len(), ids(&whole)[0].as_str(), whole.flag("more")), (26, "t1", false));
        let end = page(J::obj().with("turn", "t1").with("count", 20u64));
        assert_eq!((ids(&end)[0].as_str(), end.flag("more")), ("s1-5", true));
        let rest = page(J::obj().with("turn", "t1").with("count", 20u64).with("before", "s1-5"));
        assert_eq!((ids(&rest), rest.flag("more")), (["t1", "a1", "s1-1", "s1-2", "s1-3", "s1-4"].map(str::to_owned).to_vec(), false));
        assert!(t.page(&J::obj().with("turn", "s1-5")).is_err());
    }

    #[test]
    fn the_first_part_begins_where_its_first_line_says_and_a_short_turn_is_told_whole() {
        let mut t = long("greeted", 2);
        t.put(request(r#"{"id":"t2","kind":"turn","began":1,"end":"done","ms":5000}"#));
        for (id, kind) in [("u4", "user"), ("t4", "turn"), ("x4", "thought"), ("d4", "text")] {
            let more = if kind == "turn" { r#""began":1,"end":"done""# } else { r#""text":"Words""# };
            t.put(request(&format!(r#"{{"id":"{id}","kind":"{kind}",{more}{}}}"#, if matches!(kind, "thought" | "text") { r#","turn":"t4""# } else { "" })));
        }
        let lines: Vec<J> = t.hello(None, 6, true, true).iter().map(|line| J::parse(line).unwrap()).collect();
        assert_eq!(lines[0].get("part").unwrap().text(), r#"{"from":28,"more":true,"left":{"t2":20}}"#);
        let set: Vec<&str> = lines.iter().flat_map(|line| line.arr("set")).filter_map(|item| item.str("id")).collect();
        // The step at work from before that part comes alone.
        assert_eq!(set, ["s1-1", "u2", "t2", "s2-1", "s2-5", "s2-9", "m2", "b2", "d2", "u4", "t4", "x4", "d4"]);
        // One that goes on where it was is told what changed, and no part.
        let (epoch, n) = (t.epoch.clone(), t.n());
        assert!(J::parse(&t.hello(Some((&epoch, n)), 6, true, true)[0]).unwrap().get("part").is_none());
    }
}
