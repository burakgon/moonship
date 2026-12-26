//! What of a conversation says some words (0.49), for a client that holds a
//! part of it alone, as a phone does. The program has all of it.

use super::{J, Talk};
use crate::letters;
use std::time::{Duration, Instant};

/// No more are told at once, nor is looked for longer: what is written
/// meanwhile waits for it. The client asks on from where that ended.
const MOST: usize = 100;
const LONG: Duration = Duration::from_millis(200);
/// How much of a line is told, and of that what stands before the words.
const LINE: usize = 160;
const BEFORE: usize = 40;

/// What an item says, as a person reads it: not what a command printed.
fn says(item: &J) -> Vec<&str> {
    let of = |names: &[&str]| names.iter().filter_map(|name| item.str(name)).collect::<Vec<_>>();
    match item.str("kind").unwrap_or_default() {
        "user" | "text" | "thought" => of(&["text"]),
        "note" => of(&["text", "more"]),
        "step" => of(&["about", "title", "what"]),
        "plan" => item.arr("steps").iter().filter_map(|step| step.str("text")).collect(),
        "ask" => of(&["title", "code"]).into_iter().chain(item.arr("questions").iter().filter_map(|part| part.str("title"))).collect(),
        _ => Vec::new(),
    }
}

/// The line of `item` that has the words, with not much before them; its
/// first one where none are looked for.
fn line(item: &J, words: &str) -> Option<String> {
    let lines = says(item).into_iter().flat_map(str::lines).map(str::trim).filter(|line| !line.is_empty());
    let line = lines.into_iter().find(|line| letters::has(line, words))?;
    let at = letters::places(line, words, letters::meant, |_, _| true).first().map_or(0, |place| place.0);
    let before = line[..at].chars().count();
    let from = if before > BEFORE { line.char_indices().nth(before - BEFORE).map_or(0, |(at, _)| at) } else { 0 };
    // From the beginning of a word on.
    let from = if from == 0 { 0 } else { line[from..at].find(' ').map_or(from, |blank| from + blank + 1) };
    let told: String = line[from..].chars().take(LINE).collect();
    let (left, right) = (if from > 0 { "…" } else { "" }, if told.len() < line.len() - from { "…" } else { "" });
    Some(format!("{left}{told}{right}"))
}

impl Talk {
    /// The items that say `words`, or all of the kind `of`, the newest
    /// first; `before` one, where a client looks on.
    pub(super) fn find(&self, request: &J) -> Result<J, String> {
        let mut at = match request.str("before") {
            Some(id) => *self.ids.get(id).ok_or("There is no such item.")?,
            None => self.entries.len(),
        };
        let (words, of) = (request.str("words").unwrap_or_default().trim(), request.str("of"));
        if words.is_empty() && of.is_none() {
            return Err("Nothing is looked for.".into());
        }
        let (began, mut found) = (Instant::now(), Vec::new());
        while at > 0 && found.len() < MOST && began.elapsed() < LONG {
            at -= 1;
            let entry = &self.entries[at];
            if entry.kind == "turn" || of.is_some_and(|of| entry.kind != of) {
                continue;
            }
            let kept = if entry.item.is_none() { entry.place.and_then(|place| self.journal.read(place)) } else { None };
            let Some(item) = entry.item.as_ref().or(kept.as_ref()) else { continue };
            let Some(line) = line(item, words) else { continue };
            let mut told = J::obj().with("id", entry.id.as_str()).with("kind", entry.kind.as_str()).with("at", entry.at).with("line", line);
            if let Some(turn) = &entry.turn {
                told.set("turn", turn.as_str());
            }
            if let Some(inside) = item.str("in") {
                told.set("in", inside);
            }
            found.push(told);
        }
        let mut told = J::obj().with("found", J::Arr(found));
        if at > 0 {
            told.set("more", true);
            told.set("before", self.entries[at].id.as_str());
        }
        Ok(told)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{request, talk};
    use super::*;

    #[test]
    fn the_program_finds_what_was_said_the_newest_first_and_says_where_to_look_on() {
        let mut t = talk("find");
        t.put(request(r#"{"id":"t1","kind":"turn"}"#));
        t.put(request(r#"{"id":"u1","kind":"user","turn":"t1","text":"Mend the redirect\nof the login"}"#));
        t.put(request(r#"{"id":"s1","kind":"step","turn":"t1","verb":"run","title":"Ran","what":"cargo test redirect","out":"redirect in what it printed","state":"done"}"#));
        t.put(request(r#"{"id":"s2","kind":"step","in":"s1","verb":"run","title":"Ran","what":"ls","out":"redirect","state":"done"}"#));
        t.put(request(r#"{"id":"x1","kind":"text","text":"It keeps the query string now, whatever comes first in it, and Redirects as before."}"#));
        let found = |t: &Talk, asked: &str| {
            let told = t.find(&request(asked)).unwrap();
            let of = |item: &J| format!("{} {}", item.str("id").unwrap(), item.str("line").unwrap());
            (told.arr("found").iter().map(of).collect::<Vec<_>>(), told.str("before").map(str::to_owned))
        };
        assert_eq!(found(&t, r#"{"words":"redirect"}"#).0, ["x1 …now, whatever comes first in it, and Redirects as before.", "s1 cargo test redirect", "u1 Mend the redirect"]);
        assert_eq!(found(&t, r#"{"words":"redirect","before":"x1"}"#).0.len(), 2);
        // The person's messages, each by its first line.
        assert_eq!(found(&t, r#"{"of":"user"}"#), (vec!["u1 Mend the redirect".into()], None));
        assert!(t.find(&request(r#"{"words":" "}"#)).is_err());
        for n in 0..MOST {
            t.put(request(&format!(r#"{{"id":"m{n}","kind":"user","text":"Again {n}"}}"#)));
        }
        let (first, on) = found(&t, r#"{"of":"user"}"#);
        assert_eq!((first.len(), on.as_deref()), (MOST, Some("m0")));
        assert_eq!(found(&t, r#"{"of":"user","before":"m0"}"#), (vec!["u1 Mend the redirect".into()], None));
    }
}
