//! The part of a conversation that is held, once most of it is let go: its
//! end, and of what was said before that only what goes on, waits or is
//! named. The rest comes again with its page. So what is held is what a
//! window holds that joined the chat only now.

use super::{Conversation, Item};
use crate::chat::js::J;
use std::collections::{HashMap, HashSet};

impl Conversation {
    /// Where the part begins that is kept, by the place of its first item: at
    /// the message that began a turn, with those the agent went on in by
    /// itself, for none to be cut but, where that may be, `within` one that
    /// runs; and by then there was `enough` of what is
    /// told from the end on. None where nothing goes.
    pub fn kept_from(&self, within: bool, mut enough: impl FnMut(&Item) -> bool) -> Option<usize> {
        // What was written and noted before a turn is told before it.
        let over = |item: &Item| item.turn.is_none() && matches!(item.kind.as_str(), "user" | "note");
        let runs = self.running().filter(|_| within).map(|turn| turn.id.as_str());
        let mut full = false;
        let at = self.items.iter().rposition(|item| {
            full = full || enough(item);
            full && (item.kind == "turn" && item.j.get("joins").is_none() || runs.is_some() && item.turn.as_deref() == runs && item.inside.is_none())
        })?;
        if self.items[at].kind != "turn" {
            return Some(at);
        }
        self.items[..at].iter().rposition(|item| !over(item)).map(|last| last + 1)
    }

    /// Lets go of what lies before the item at place `at`, but for the turns
    /// and the steps that what is kept is in, what goes on or waits, and what
    /// the state names.
    pub fn let_go(&mut self, at: usize) {
        let Some(floor) = self.items.get(at).map(|item| item.at).filter(|_| at > 0) else { return };
        let ids = |key: &str| self.state.arr(key).iter().filter_map(J::as_str);
        let todos = self.state.get("todos").and_then(|todos| todos.str("item"));
        let mut kept: HashSet<&str> = ids("asks").chain(ids("queue")).chain(todos).chain(self.going().map(|item| item.id.as_str())).collect();
        let mut stays = vec![true; self.items.len()];
        // From the end on: what an item is in was told before it.
        for (n, item) in self.items.iter().enumerate().rev() {
            let waits = item.kind == "user" && (item.str("state") == "waiting" || item.j.flag("unread"));
            stays[n] = n >= at || waits || kept.contains(item.id.as_str());
            if stays[n] {
                kept.extend(item.turn.as_deref().into_iter().chain(item.inside.as_deref()));
            }
        }
        // A turn that is over and of which something is kept says of how many
        // steps it was, and has the rest come as it is opened.
        let mut steps: HashMap<&str, usize> = HashMap::new();
        for item in self.items.iter().filter(|item| item.kind == "step" && item.inside.is_none()) {
            *steps.entry(item.turn.as_deref().unwrap_or_default()).or_default() += 1;
        }
        let cut = self.items[..at].iter().zip(&stays).filter(|(item, stays)| **stays && item.kind == "turn" && item.j.get("end").is_some());
        let left: Vec<(String, usize)> = cut.filter(|(item, _)| self.folds && !self.lacks(item)).map(|(item, _)| (item.id.clone(), steps.get(item.id.as_str()).copied().unwrap_or_default())).collect();
        self.left.extend(left);
        let mut stays = stays.into_iter();
        self.items.retain(|_| stays.next().unwrap_or(true));
        self.items.shrink_to_fit();
        (self.floor, self.more) = (Some(floor), true);
        self.reindex();
        self.index.shrink_to_fit();
        let Self { index, left, doing_since, .. } = self;
        left.retain(|turn, _| index.contains_key(turn));
        doing_since.retain(|step, _| index.contains_key(step));
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::long;
    use super::*;

    fn ids(c: &Conversation) -> Vec<String> {
        c.items.iter().map(|item| item.id.clone()).collect()
    }

    /// The page before the first item held, as the program tells it: `count`
    /// items of `all`.
    fn page(c: &mut Conversation, all: &[J], count: usize) {
        let first = c.first().unwrap().at;
        let before = all.partition_point(|item| item.num("at").unwrap() < first);
        let items = &all[before.saturating_sub(count)..before];
        let told = J::obj().with("items", J::Arr(items.to_vec())).with("more", before > count).with("part", J::obj().with("from", items[0].num("at").unwrap()).with("left", J::obj()));
        c.older(&told);
    }

    #[test]
    fn what_is_let_go_comes_again_with_its_pages_and_all_is_as_it_was() {
        let mut c = long::held(1_000, 20);
        let (was, all) = (ids(&c), c.items.iter().map(|item| item.j.clone()).collect::<Vec<_>>());
        let mut told = 0;
        let at = c.kept_from(false, |_| { told += 1; told >= 300 }).unwrap();
        // The turn that has the three hundredth from the end is kept whole,
        // with the message that began it.
        assert!((300..320).contains(&(was.len() - at)) && c.items[at].kind == "user" && c.items[at + 1].kind == "turn");
        c.let_go(at);
        assert!(ids(&c) == was[at..] && c.more && c.first().unwrap().id == was[at]);
        assert_eq!((c.running().unwrap().id.as_str(), c.lacking().len(), c.index_of(&was[at])), ("t", 0, Some(0)));
        // What goes on is told and grows as before.
        assert!(c.apply(&J::parse(r#"{"n":2,"grow":{"id":"x","from":5,"text":" so"}}"#).unwrap()).items);
        while c.more {
            page(&mut c, &all, 60);
        }
        assert_eq!(ids(&c), was);
        assert!(c.items.windows(2).all(|two| two[0].at < two[1].at));
    }

    #[test]
    fn turns_that_are_shown_as_one_are_kept_or_let_go_together() {
        let mut c = Conversation::default();
        c.apply(&J::parse(r#"{"hello":1,"epoch":"e","chat":"c","part":{"from":1,"more":false,"left":{}}}"#).unwrap());
        let turn = |n: u32, joins: &str| {
            let at = n * 10;
            let began = if joins.is_empty() { format!(r#""id":"u{n}","kind":"user","text":"Go","state":"sent""#) } else { format!(r#""id":"w{n}","kind":"note","of":"why","text":"It ended.""#) };
            format!(r#"{{{began},"at":{at}}},{{"id":"t{n}","kind":"turn","at":{},"end":"done"{joins}}},{{"id":"x{n}","kind":"text","turn":"t{n}","at":{},"text":"So."}}"#, at + 1, at + 2)
        };
        let joins = r#","joins":"t2""#;
        c.apply(&J::parse(&format!(r#"{{"n":1,"set":[{},{},{},{}]}}"#, turn(1, ""), turn(2, ""), turn(3, joins), turn(4, joins))).unwrap());
        // Enough is there in the last of them already.
        assert_eq!(c.kept_from(false, |_| true).map(|at| c.items[at].id.clone()).as_deref(), Some("u2"));
    }

    #[test]
    fn what_goes_on_or_waits_and_what_the_rest_is_in_is_kept_however_old_it_is() {
        let mut c = Conversation::default();
        let tell = |c: &mut Conversation, text: &str| c.apply(&J::parse(text).unwrap());
        tell(&mut c, r#"{"hello":1,"epoch":"e","chat":"c","part":{"from":1,"more":false,"left":{"t0":7}}}"#);
        let turn = |n: u32, at: u32, end: &str| format!(r#"{{"id":"u{n}","kind":"user","at":{at},"text":"Go","state":"sent"}},{{"id":"t{n}","kind":"turn","at":{}{end}}}"#, at + 1);
        let step = |id: &str, at: u32, turn: u32, more: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t{turn}","at":{at},"verb":"run"{more}}}"#);
        let done = r#","end":"done","ms":9"#;
        let items = [
            turn(0, 1, done),
            turn(1, 10, done),
            step("a", 12, 1, r#","state":"done""#),
            // It works on, though its turn is over; and an agent's that ended
            // later, in what is kept.
            step("b", 13, 1, r#","state":"doing""#),
            step("g", 14, 1, r#","state":"done""#),
            r#"{"id":"w","kind":"user","at":15,"text":"Then this","state":"waiting"}"#.into(),
            step("list", 16, 1, r#","state":"done""#),
            r#"{"id":"n","kind":"note","at":18,"text":"The model is another now"}"#.into(),
            turn(2, 20, done),
            step("g1", 22, 1, r#","state":"done","in":"g""#),
            turn(3, 30, ""),
            step("c", 32, 3, r#","state":"done""#),
        ];
        tell(&mut c, &format!(r#"{{"n":1,"set":[{}],"state":{{"phase":"working","todos":{{"item":"list"}}}}}}"#, items.join(",")));
        tell(&mut c, r#"{"n":1,"ready":true}"#);
        // Nothing before the first, and with the last alone that one stays.
        assert_eq!((c.kept_from(false, |_| false), c.kept_from(false, |item| item.id == "u0")), (None, None));
        assert_eq!(c.kept_from(false, |_| true).map(|at| c.items[at].id.as_str()), Some("u3"));
        let at = c.kept_from(false, |item| item.id == "t2").unwrap();
        assert_eq!(c.items[at].id, "n");
        c.let_go(at);
        assert_eq!(ids(&c), ["t1", "b", "g", "w", "list", "n", "u2", "t2", "g1", "u3", "t3", "c"]);
        // The turn some of them are in says of how many steps it was, and the
        // rest of it comes as it is opened. Of the one before it nothing is
        // held.
        assert_eq!((c.steps_of("t1"), c.steps_of("t0"), c.lacks(c.get("t1").unwrap()), c.lacks(c.get("t2").unwrap())), (Some(4), None, true, false));
        assert!(c.alone(c.get("b").unwrap()) && !c.alone(c.get("g").unwrap()) && c.first().unwrap().id == "n");
        assert_eq!(c.going().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["b"]);
        // One of those that went is told anew: its page brings it.
        assert!(!tell(&mut c, &format!(r#"{{"n":2,"set":[{}]}}"#, step("a", 12, 1, r#","state":"failed""#))).items);
        assert!(c.whole_turn("t1", &J::parse(&format!(r#"{{"items":[{},{}],"more":false}}"#, turn(1, 10, done), step("a", 12, 1, r#","state":"failed""#))).unwrap()));
        assert!(!c.left.contains_key("t1") && c.get("a").is_some());
    }
}
