//! What of a conversation says some words (0.49), for a client that holds a
//! part of it alone, as a phone does. The program has all of it.

use super::{J, Talk};
use crate::{
    chat::{diff, outline, printed, reason},
    letters,
};
use std::time::{Duration, Instant};

/// No more are told at once, nor is looked for longer: what is written
/// meanwhile waits for it. The client asks on from where that ended.
const MOST: usize = 100;
const LONG: Duration = Duration::from_millis(200);
/// How much of a line is told, and of that what stands before the words.
const LINE: usize = 160;
const BEFORE: usize = 40;
/// Behind so many words of sub-agents an answer is not looked for.
const TRIES: usize = 20;

/// What an item says, as a person reads it: not what a command printed or an
/// edit changed, which a client asks for by itself.
fn says(item: &J) -> Vec<&str> {
    let of = |names: &[&str]| names.iter().filter_map(|name| item.str(name)).collect::<Vec<_>>();
    match item.str("kind").unwrap_or_default() {
        "user" | "text" | "thought" => of(&["text"]),
        "note" => of(&["text", "more"]),
        // A sub-agent goes by what it was given.
        "step" if item.str("verb") == Some("agent") => {
            let given = item.str("what").unwrap_or_default().lines().find(|line| !line.trim().is_empty());
            given.or(item.str("title")).into_iter().collect()
        }
        // What it is for stands where what it does would.
        "step" => of(if item.str("about").is_some_and(|about| !about.trim().is_empty()) { &["about", "what"] } else { &["title", "what"] }),
        "plan" => item.arr("steps").iter().filter_map(|step| step.str("does").filter(|_| step.str("state") == Some("doing")).or(step.str("text"))).collect(),
        // Over, an approval is what it was for, with why the agent had asked,
        // and a question stands with what was answered.
        "ask" => {
            let answers = item.get("answer").and_then(|answer| answer.get("answers"));
            let said = of(if item.str("state") == Some("open") { &["title", "code"] } else if changes(item).is_some() { &["what"] } else { &["code"] });
            let why = Some(reason::stays(item)).filter(|why| !why.is_empty());
            said.into_iter().chain(item.arr("questions").iter().flat_map(|part| part.str("title").into_iter().chain(answered(part, answers)))).chain(why).collect()
        }
        _ => Vec::new(),
    }
}

/// What was answered to a question of a card: the names of what was chosen,
/// and a person's own words.
fn answered<'a>(part: &'a J, answers: Option<&'a J>) -> impl Iterator<Item = &'a str> {
    let given = answers.map_or(&[][..], |answers| answers.arr(part.str("id").unwrap_or_default()));
    let name = |id: &str| part.arr("choices").iter().find(|choice| choice.str("id") == Some(id))?.str("name");
    given.iter().filter_map(J::as_str).map(move |id| name(id).unwrap_or(id))
}

/// The line of `item` that has the words, with not much before them, and how
/// many times all of it has them; its first one where none are looked for.
fn line(item: &J, words: &str) -> Option<(String, usize)> {
    line_of(says(item).into_iter().flat_map(str::lines), words)
}

fn line_of<'a>(lines: impl Iterator<Item = &'a str>, words: &str) -> Option<(String, usize)> {
    let mut lines = lines.map(str::trim).filter(|line| !line.is_empty());
    if words.is_empty() {
        return lines.next().map(|line| (cut(line, words), 1));
    }
    let times = |line: &str| letters::places(line, words, letters::meant, |_, _| true).len();
    let first = lines.find(|line| letters::has(line, words))?;
    Some((cut(first, words), times(first) + lines.map(times).sum::<usize>()))
}

/// What an edit changed, or one that was asked for.
fn changes(item: &J) -> Option<&str> {
    item.str("diff").filter(|diff| !diff.is_empty())
}

/// The same of what came of a step: what its command printed, what it read or
/// found, of its letters alone, without their colours; or the lines of what
/// was changed, which stand in the place of what is said of that.
fn came(item: &J, words: &str) -> Option<(String, usize)> {
    if words.is_empty() || !(item.str("kind") == Some("step") || item.str("kind") == Some("ask") && item.str("state") != Some("open")) {
        return None;
    }
    match changes(item) {
        Some(diff) => line_of(diff::read(diff).filter_map(|part| if let diff::Line::Of(_, _, line) = part { Some(line) } else { None }), words),
        None => line_of(printed::words(printed::said(item)).lines(), words),
    }
}

fn cut(line: &str, words: &str) -> String {
    let at = letters::places(line, words, letters::meant, |_, _| true).first().map_or(0, |place| place.0);
    let before = line[..at].chars().count();
    let from = if before > BEFORE { line.char_indices().nth(before - BEFORE).map_or(0, |(at, _)| at) } else { 0 };
    // From the beginning of a word on.
    let from = if from == 0 { 0 } else { line[from..at].find(' ').map_or(from, |blank| from + blank + 1) };
    let told: String = line[from..].chars().take(LINE).collect();
    let (left, right) = (if from > 0 { "…" } else { "" }, if told.len() < line.len() - from { "…" } else { "" });
    format!("{left}{told}{right}")
}

impl Talk {
    /// The items that say `words`, or all of the kind `of`, the newest
    /// first; `before` one, where a client looks on.
    pub(super) fn find(&self, request: &J) -> Result<J, String> {
        let mut at = match request.str("before") {
            Some(id) => *self.ids.get(id).ok_or("There is no such item.")?,
            None => self.entries.len(),
        };
        let (words, of, outs) = (request.str("words").unwrap_or_default().trim(), request.str("of"), request.flag("out"));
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
            // One that waits stands in no place of the conversation yet.
            if of == Some("user") && (item.str("state") == Some("waiting") || item.str("in").is_some()) {
                continue;
            }
            // Every message of the person's has a line, whatever it is of.
            let listed = words.is_empty() && entry.kind == "user";
            let said = if listed { Some((cut(outline::line(item), words), 1)) } else { line(item, words) };
            let came = if outs { came(item, words) } else { None };
            let of_these = |found: &Option<(String, usize)>| found.as_ref().map_or(0, |(_, times)| *times);
            let (times, out) = (of_these(&said) + of_these(&came), of_these(&came));
            let Some((line, _)) = said.or(came) else { continue };
            let text = Some(outline::words(item.str("text").unwrap_or_default())).filter(|text| listed && !text.is_empty() && *text != line);
            let mut told = J::obj().with("id", entry.id.as_str()).with("kind", entry.kind.as_str()).with("at", entry.at).with("line", line);
            if times > 1 {
                told.set("times", times as u64);
            }
            if out > 0 {
                told.set("out", out as u64);
            }
            // What a sub-agent did is in the turn its step is in.
            let inside = item.str("in");
            let outer = inside.and_then(|step| self.ids.get(step)).and_then(|at| self.entries[*at].turn.as_deref());
            if let Some(turn) = entry.turn.as_deref().or(outer) {
                told.set("turn", turn);
            }
            if let Some(inside) = inside {
                told.set("in", inside);
            }
            if let Some(began) = self.said_at(at) {
                told.set("said", began);
            }
            if let Some(text) = text {
                told.set("text", text);
            }
            if listed {
                self.tell_what_came(at, &mut told);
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

    /// Says of the message at `at` what came of it: the last the agent said in
    /// the turn it began, or what it asks since, and how many steps that took,
    /// where the turn has it. Of one sent into a turn, what was said next.
    fn tell_what_came(&self, at: usize, told: &mut J) {
        let (into, after) = (self.entries[at].turn.is_some(), &self.entries[at + 1..]);
        let ends = after.iter().position(|entry| entry.kind == "user" && (into || entry.turn.is_none())).unwrap_or(after.len());
        let after = &after[..ends];
        // A sub-agent's words are no answer.
        let read = |entry: &super::Entry| self.item(&entry.id).filter(|item| item.get("in").is_none());
        let of = |kinds: &'static [&str]| after.iter().filter(move |entry| kinds.contains(&entry.kind.as_str()));
        let said = if into { of(&["text"]).find_map(read) } else { of(&["text", "ask"]).rev().take(TRIES).find_map(read) };
        if let Some(asked) = said.as_ref().filter(|said| said.str("kind") == Some("ask")) {
            told.set("asked", outline::asked(asked));
        } else if let Some(answer) = said.and_then(|said| outline::answered(said.str("text")?)) {
            told.set("answer", answer);
        }
        let steps: f64 = if into { 0. } else { of(&["turn"]).filter_map(|turn| self.item(&turn.id)?.num("steps")).sum() };
        if steps > 0. {
            told.set("steps", steps);
        }
    }

    /// When the message at `at` was said, in ms since 1970: as the turn began
    /// that it began. Of any other item, and of a message sent into a turn,
    /// no time is known.
    fn said_at(&self, at: usize) -> Option<f64> {
        let message = Some(&self.entries[at]).filter(|entry| entry.kind == "user" && entry.turn.is_none())?;
        let next = self.entries[at + 1..].iter().find(|entry| entry.kind != message.kind).filter(|entry| entry.kind == "turn")?;
        let kept = if next.item.is_none() { next.place.and_then(|place| self.journal.read(place)) } else { None };
        next.item.as_ref().or(kept.as_ref())?.num("began").filter(|began| *began > 1e12)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{request, talk};
    use super::*;

    #[test]
    fn the_program_finds_what_was_said_the_newest_first_and_says_where_to_look_on() {
        let mut t = talk("find");
        t.put(request(r#"{"id":"u1","kind":"user","text":"Mend the redirect\nof the login: the redirect alone"}"#));
        t.put(request(r#"{"id":"t1","kind":"turn","began":1766700000000}"#));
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
        // How often, in which turn, that of a sub-agent's step too, and when a
        // message was said.
        let told = |t: &Talk, words: &str| t.find(&J::obj().with("words", words)).unwrap().arr("found").last().unwrap().clone();
        let mended = told(&t, "redirect");
        assert_eq!((mended.num("times"), mended.str("turn"), mended.num("said")), (Some(2.), None, Some(1766700000000.)));
        let listed = told(&t, "ls");
        assert_eq!((listed.str("id"), listed.str("in"), listed.str("turn"), listed.num("said")), (Some("s2"), Some("s1"), Some("t1"), None));
        // What a command printed is looked through where that is asked for:
        // its words come after those of its line, without their colours.
        t.put(request(r#"{"id":"s3","kind":"step","turn":"t1","verb":"run","title":"Ran","what":"make","out":"ok\n\u001b[31mre\u001b[0mdirect, redirect\n","state":"failed"}"#));
        assert_eq!(found(&t, r#"{"words":"redirect"}"#).0.len(), 3);
        let whole = found(&t, r#"{"words":"redirect","out":true}"#).0;
        assert_eq!(whole, ["s3 redirect, redirect", "x1 …now, whatever comes first in it, and Redirects as before.", "s2 redirect", "s1 cargo test redirect", "u1 Mend the redirect"]);
        let told = t.find(&request(r#"{"words":"redirect","out":true}"#)).unwrap();
        let of: Vec<_> = told.arr("found").iter().map(|item| (item.num("times"), item.num("out"))).collect();
        assert_eq!(of, [(Some(2.), Some(2.)), (None, None), (None, Some(1.)), (Some(2.), Some(1.)), (Some(2.), None)]);
        // Of a card that is over what its row says is found: the questions
        // with what was answered, and what was allowed, not that it asked.
        t.put(request(r#"{"id":"a1","kind":"ask","of":"choose","state":"answered","title":"Redirects","questions":[{"id":"q1","title":"Which status?","choices":[{"id":"found","name":"302, as a redirect"},{"id":"moved","name":"301, for good"}]}],"answer":{"answers":{"q1":["found","and redirect twice"]}}}"#));
        t.put(request(r#"{"id":"a2","kind":"ask","of":"allow","state":"answered","title":"Run this to redirect?","code":"make","why":"For a sub-agent: Planner\nThe sandbox blocked it.","choices":[],"answer":{"choice":"yes"}}"#));
        let over = t.find(&request(r#"{"words":"redirect"}"#)).unwrap();
        let newest = &over.arr("found")[0];
        assert_eq!((newest.str("id"), newest.str("line"), newest.num("times")), (Some("a1"), Some("302, as a redirect"), Some(2.)));
        assert_eq!(found(&t, r#"{"words":"301"}"#).0, Vec::<String>::new());
        // So is why the agent had asked, but not whose it was.
        assert_eq!((found(&t, r#"{"words":"sandbox"}"#).0, found(&t, r#"{"words":"planner"}"#).0), (vec!["a2 The sandbox blocked it.".to_owned()], vec![]));
        // Of an edit the lines it changed are found where that is asked for, in
        // the place of what is said of it; and a sub-agent goes by what it was
        // given.
        t.put(request(r#"{"id":"e1","kind":"step","verb":"edit","title":"Edited","what":"src/login.rs","out":"The redirect is updated.","diff":"--- a/src/login.rs\n+++ b/src/login.rs\n@@ -1 +1,2 @@\n-redirect();\n+keep();\n+redirect(redirect);\n","state":"done"}"#));
        t.put(request(r#"{"id":"g1","kind":"step","verb":"agent","title":"Asked about a redirect","what":"\nWho calls redirect?\nTell me of each redirect.","state":"done"}"#));
        let newest = |asked: &str| t.find(&request(asked)).unwrap().arr("found").iter().take(2).map(|item| (item.str("id").unwrap().to_owned(), item.num("times"), item.num("out"))).collect::<Vec<_>>();
        assert_eq!(newest(r#"{"words":"redirect","out":true}"#), [("g1".into(), None, None), ("e1".into(), Some(3.), Some(3.))]);
        assert_eq!(newest(r#"{"words":"redirect"}"#), [("g1".into(), None, None), ("a1".into(), Some(2.), None)]);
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

    #[test]
    fn each_message_of_the_persons_is_told_with_what_came_of_it() {
        let mut t = talk("find-came");
        for item in [
            r#"{"id":"u1","kind":"user","text":"Mend the parser\nand say why it lost the last line"}"#,
            r#"{"id":"t1","kind":"turn","began":1766700000000,"ms":9000,"end":"done","steps":3}"#,
            r#"{"id":"x1","kind":"text","turn":"t1","text":"I look at it first."}"#,
            r#"{"id":"s1","kind":"step","turn":"t1","verb":"agent","title":"Agent","state":"done"}"#,
            r#"{"id":"u2","kind":"user","turn":"t1","text":"> **src/a.rs**\n> let a = 1;\n\nAnd this one"}"#,
            r#"{"id":"x2","kind":"text","turn":"t1","text":"That one **too**. Then the rest."}"#,
            r#"{"id":"x3","kind":"text","turn":"t1","text":"It keeps the last line now. It was cut."}"#,
            r#"{"id":"x4","kind":"text","turn":"t1","in":"s1","text":"A report"}"#,
            r#"{"id":"u3","kind":"user","text":"","files":[{"name":"a.png","type":"image/png"}]}"#,
            r#"{"id":"t2","kind":"turn","began":1766700100000}"#,
            r#"{"id":"x5","kind":"text","turn":"t2","text":"One question."}"#,
            r#"{"id":"a1","kind":"ask","turn":"t2","of":"choose","state":"open","title":"Which **one**?"}"#,
            r#"{"id":"u4","kind":"user","text":"Go on"}"#,
        ] {
            t.put(request(item));
        }
        let told = t.find(&request(r#"{"of":"user"}"#)).unwrap();
        let of = |item: &J| ["id", "line", "text", "answer", "asked"].map(|name| item.str(name).unwrap_or("-").to_owned()).join(" | ") + &item.num("steps").map_or(String::new(), |n| format!(" | {n}"));
        assert_eq!(
            told.arr("found").iter().map(of).collect::<Vec<_>>(),
            [
                "u4 | Go on | - | - | -",
                "u3 | A picture | - | - | Which one?",
                "u2 | And this one | - | That one too. | -",
                "u1 | Mend the parser | Mend the parser and say why it lost the last line | It keeps the last line now. | - | 3",
            ]
        );
        // Only where all of them are asked for.
        assert!(t.find(&request(r#"{"of":"user","words":"parser"}"#)).unwrap().arr("found")[0].get("answer").is_none());
    }
}
