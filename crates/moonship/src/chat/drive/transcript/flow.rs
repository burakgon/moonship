//! What Claude writes, as Moonship's mod in Claude Code tells it while it is
//! written (`extensions/claude`). The transcript has each part of an answer
//! only once that is whole, and is written down a moment later still: by then
//! the mod may be at the next answer, or the one after. So both tell the same
//! parts in the same order, and either may be first with one.
//!
//! In the chat they stand in the order of the transcript at every moment: what
//! that has, and behind it what it has not yet. An item the transcript brings
//! takes the place before those ([`super::AHEAD_OF`]), and what was told of
//! an answer stays where it is when the transcript has it. What it never had
//! goes once it has what came after that.
use super::super::claude::tools;
use super::{Event, J, WROTE};
use crate::chat::talk::AHEAD_OF;
use std::collections::VecDeque;

/// The most rows kept that nobody told: more than one answer has.
const ROWS: usize = 64;

/// A part of an answer as the mod tells it, or something else the chat has
/// that the transcript has not: the card of what the Terminal asks.
#[derive(Debug)]
struct Part {
    /// The request it answers, by the mod's name for it, its place in that,
    /// and between when it was written, as far as the mod told.
    at: String,
    index: usize,
    began: Option<f64>,
    until: Option<f64>,
    /// The item it is told as, and what it is.
    id: String,
    what: What,
    text: String,
    /// When it was first heard of.
    heard: f64,
    /// How much of it was told; and the turn it is in, where that is another
    /// than the one that runs in the transcript.
    told: usize,
    turn: Option<String>,
    /// Nothing more comes of it.
    whole: bool,
    /// The transcript has it. And where it has none of its words, as of a
    /// thought: when it wrote that down, the kind of item it is there, and
    /// what comes after it.
    written: bool,
    wordless: Option<(f64, &'static str)>,
    next: Option<String>,
}

#[derive(Debug, PartialEq)]
enum What {
    Text,
    Thought,
    /// Its name, and as much of its input as is known.
    Tool(String, J),
    /// Not of an answer.
    Card,
}

/// Words the transcript tells.
#[derive(Debug)]
pub(super) struct Row {
    pub when: f64,
    /// Their place in the answer, where Claude Code says it.
    pub index: Option<usize>,
    pub thought: bool,
    /// The kind of item they are.
    pub kind: &'static str,
    pub words: String,
    /// The turn they are in.
    pub turn: String,
    /// The item the transcript told next.
    pub next: Option<String>,
}

impl Row {
    fn wordless(&self) -> bool {
        self.words.trim().is_empty()
    }
}

impl Part {
    /// Whether it is what `row` tells: the words so far are its beginning.
    fn is(&self, row: &Row) -> bool {
        let kind = match self.what {
            What::Text => !row.thought,
            What::Thought => row.thought,
            _ => false,
        };
        let during = self.began.is_none_or(|began| began <= row.when) && self.until.is_none_or(|until| row.when < until);
        let words = || if row.wordless() { row.thought } else { row.words.trim_start().starts_with(self.text.trim()) };
        kind && during && row.index.is_none_or(|index| index == self.index) && words()
    }

    /// The chat has it and the transcript has not.
    fn ahead(&self) -> bool {
        self.told > 0 && !self.written
    }
}

/// What was told of the turn that runs and the transcript has not yet, and
/// what it has that was not told.
#[derive(Debug, Default)]
pub(super) struct Flow {
    /// The request whose answer is written now, when that began, where the
    /// mod says it, and which of its parts.
    at: String,
    began: Option<f64>,
    index: usize,
    parts: Vec<Part>,
    /// Words the transcript was first with, in their order: the last ones.
    rows: VecDeque<Row>,
    /// When the last turn ended, or the one that runs began: what comes of a
    /// request of before is late.
    ended: f64,
}

impl Flow {
    pub fn at(&self) -> &str {
        &self.at
    }

    /// What is written from here on is the answer to request `at`, begun at
    /// `began`: none where a mod of before does not say it, and nothing tells
    /// then what of the transcript is of an answer of before.
    pub fn begins(&mut self, at: &str, began: Option<f64>) {
        if self.at == at {
            return;
        }
        self.whole();
        self.parts.retain(|part| !part.written || part.wordless.is_some());
        match began {
            Some(began) => {
                self.parts.iter_mut().filter(|part| part.until.is_none()).for_each(|part| part.until = Some(began));
                self.rows.retain(|row| row.when >= began);
            }
            None if self.at.is_empty() => {}
            None => self.rows.clear(),
        }
        (self.at, self.began, self.index) = (at.to_owned(), began, 0);
    }

    /// The next pieces of the answer to request `at`, heard at `now`. What
    /// goes with them: it was cut off on its way and is written anew.
    pub fn takes(&mut self, at: &str, pieces: &[J], now: f64) -> Vec<String> {
        self.begins(at, None);
        let mut gone = Vec::new();
        for piece in pieces {
            let J::Arr(piece) = piece else { continue };
            let Some(index) = piece.first().and_then(J::as_num) else {
                self.whole();
                continue;
            };
            let index = index as usize;
            if index < self.index {
                gone.extend(self.goes(|part| part.at == at));
            }
            if index != self.index {
                self.whole();
            }
            self.index = index;
            let part = |id: String, what: What, text: &str| Part {
                at: at.to_owned(),
                index,
                began: self.began,
                until: None,
                id,
                what,
                text: text.to_owned(),
                heard: now,
                told: 0,
                turn: None,
                whole: false,
                written: false,
                wordless: None,
                next: None,
            };
            let new = match piece.as_slice() {
                [_, J::Str(more), kind @ ..] => {
                    if let Some(part) = self.parts.iter_mut().find(|part| part.at == at && part.index == index && matches!(part.what, What::Text | What::Thought)) {
                        part.text.push_str(more);
                        continue;
                    }
                    part(format!("w-{at}.{index}"), if kind.is_empty() { What::Text } else { What::Thought }, more)
                }
                [_, tool] => {
                    let (Some(id), Some(name)) = (tool.str("id"), tool.str("name")) else { continue };
                    let input = tool.get("input").cloned().unwrap_or_default();
                    if let Some(part) = self.parts.iter_mut().find(|part| part.id == id) {
                        // Told once more with what is known by now.
                        (part.what, part.told) = (What::Tool(name.to_owned(), input), 0);
                        continue;
                    }
                    part(id.to_owned(), What::Tool(name.to_owned(), input), "")
                }
                _ => continue,
            };
            self.parts.push(new);
        }
        gone
    }

    /// Nothing more comes of the part that was written.
    fn whole(&mut self) {
        let at = &self.at;
        self.parts.iter_mut().filter(|part| part.at == *at).for_each(|part| part.whole = true);
    }

    /// Those that are meant and the transcript has not go: their items.
    fn goes(&mut self, meant: impl Fn(&Part) -> bool) -> Vec<String> {
        let mut gone = Vec::new();
        self.parts.retain(|part| {
            let goes = !part.written && meant(part);
            if goes && part.told > 0 && part.what != What::Card {
                gone.push(part.id.clone());
            }
            !goes
        });
        gone
    }

    /// Something else stands in the chat since `now`, item `id`, that the
    /// transcript has not: what it wrote down before comes before it.
    pub fn stands(&mut self, id: &str, now: f64) {
        if self.parts.iter().any(|part| part.id == id) {
            return;
        }
        let card = Part { at: String::new(), index: 0, began: None, until: None, id: id.to_owned(), what: What::Card, text: String::new(), heard: now, told: 1, turn: None, whole: true, written: false, wordless: None, next: None };
        self.parts.push(card);
    }

    /// The transcript has part `at`: what was told before that and it does
    /// not have, it never will. Their items.
    fn has(&mut self, at: usize) -> Vec<String> {
        self.parts[at].written = true;
        let heard: Vec<String> = self.parts[..at].iter().map(|part| part.id.clone()).collect();
        self.goes(|part| heard.contains(&part.id))
    }

    /// The transcript has something of an answer, written at `when`, that
    /// was not told: what was told before that is over in the same way.
    fn had(&mut self, when: f64) -> Vec<String> {
        self.goes(|part| part.told > 0 && part.heard < when)
    }

    /// The transcript tells `row`: the item it is, where it was told before,
    /// with its words, and what goes. None where it is one of its own, or
    /// has no words: those come of the mod alone.
    pub fn writes(&mut self, row: Row) -> (Option<String>, Vec<String>) {
        let Some(at) = self.parts.iter().position(|part| !part.written && part.is(&row)) else {
            let gone = self.had(row.when);
            self.rows.push_back(row);
            if self.rows.len() > ROWS {
                self.rows.pop_front();
            }
            return (None, gone);
        };
        let part = &mut self.parts[at];
        if row.wordless() {
            part.wordless = Some((row.when, row.kind));
            part.turn = Some(row.turn);
        }
        let told = (part.told > 0 && part.wordless.is_none()).then(|| part.id.clone());
        (told, self.has(at))
    }

    /// The transcript has the call of tool `id`, written at `when`: what goes.
    pub fn uses(&mut self, id: &str, when: f64) -> Vec<String> {
        match self.parts.iter().position(|part| part.id == id) {
            Some(at) => self.has(at),
            None => self.had(when),
        }
    }

    /// Whether tool call `id` is a step of the chat that the transcript has not.
    pub fn shows(&self, id: &str) -> bool {
        self.parts.iter().any(|part| part.id == id && part.ahead() && matches!(part.what, What::Tool(..)))
    }

    /// Before which item one stands that the transcript has since `when`.
    pub fn before(&self, when: f64) -> Option<&str> {
        self.parts.iter().find(|part| part.ahead() && (part.what != What::Card || part.heard >= when)).map(|part| part.id.as_str())
    }

    /// The transcript told the new item `id`: it comes after what it wrote
    /// down without its words.
    pub fn followed(&mut self, id: &str) {
        self.rows.iter_mut().rev().take_while(|row| row.next.is_none()).for_each(|row| row.next = Some(id.to_owned()));
        self.parts.iter_mut().filter(|part| part.wordless.is_some() && part.next.is_none()).for_each(|part| part.next = Some(id.to_owned()));
    }

    /// Tells what was not told yet, in turn `turn`, of a conversation of
    /// `folder`; `has` says whether the transcript has a tool's call. What
    /// answers a request since `ahead` is in the turn there, which the
    /// transcript does not have yet.
    pub fn tell(&mut self, turn: Option<&str>, ahead: Option<(f64, &str)>, folder: &str, has: impl Fn(&str) -> bool) -> Vec<Event> {
        let mut events = Vec::new();
        let (rows, ended) = (&mut self.rows, self.ended);
        for part in &mut self.parts {
            if let Some((since, ahead)) = ahead
                && part.turn.is_none()
                && part.what != What::Card
                && part.began.unwrap_or(part.heard) >= since
            {
                part.turn = Some(ahead.to_owned());
            }
            if part.told == 0 && !part.written {
                match rows.iter().position(|row| part.is(row) && (!row.wordless() || part.began.is_some())) {
                    // Its words come of the mod alone, in the place where the
                    // transcript has it.
                    Some(at) if rows[at].wordless() => {
                        let Some(row) = rows.drain(..=at).next_back() else { continue };
                        (part.written, part.wordless, part.next, part.turn) = (true, Some((row.when, row.kind)), row.next, Some(row.turn));
                    }
                    // Told by the transcript, as far as it goes.
                    Some(at) => {
                        if part.whole {
                            rows.drain(..=at);
                            part.written = true;
                        }
                        continue;
                    }
                    None if part.began.is_some_and(|began| began <= ended) => continue,
                    None => {}
                }
            }
            let Some(turn) = part.turn.as_deref().or(turn).filter(|_| !part.written || part.wordless.is_some()) else { continue };
            if let What::Tool(name, input) = &part.what {
                // Asked of the person, or a list of its own: a card, no step.
                let card = matches!(name.as_str(), "AskUserQuestion" | "ExitPlanMode") || tools::Tasks::keeps(name);
                part.written = has(&part.id);
                if part.told == 0 && !card && !part.written {
                    events.push(Event::Set(tools::begun(&part.id, name, input, folder).with("turn", turn)));
                    part.told = 1;
                }
                continue;
            }
            let closes = part.whole && part.wordless.is_some();
            if part.text.trim().is_empty() || part.told == part.text.len() && !closes {
                continue;
            }
            if part.told > 0 && !closes {
                events.push(Event::Grow { id: part.id.clone(), field: "text", text: part.text[part.told..].to_owned() });
            } else {
                let kind = part.wordless.map_or(if part.what == What::Thought { "thought" } else { "text" }, |(_, kind)| kind);
                let mut item = J::obj().with("id", part.id.as_str()).with("kind", kind).with("text", part.text.as_str()).with("turn", turn);
                if !closes {
                    item.set("open", true);
                }
                if let Some((when, _)) = part.wordless {
                    item.set(WROTE, when);
                }
                if let Some(next) = part.next.as_deref().filter(|_| part.told == 0) {
                    item.set(AHEAD_OF, next);
                }
                events.push(Event::Set(item));
            }
            part.told = part.text.len();
        }
        self.parts.retain(|part| !(part.whole && part.wordless.is_some()));
        events
    }

    /// The turn it was told in goes, and what comes is of another: told
    /// there once more. Its items as they were.
    pub fn anew(&mut self) -> Vec<String> {
        let ahead = self.parts.iter_mut().filter(|part| part.ahead() && part.what != What::Card);
        ahead.map(|part| (part.told = 0, part.id.clone()).1).collect()
    }

    /// Turn `turn` is over since `when`: what the transcript never had of it
    /// goes. Where the person cut it off, its words stay as they stand in the
    /// Terminal.
    pub fn over(&mut self, cut: bool, turn: &str, when: f64) -> Vec<Event> {
        self.ended = when;
        let (mut events, mut gone) = (Vec::new(), Vec::new());
        for mut part in std::mem::take(&mut self.parts) {
            // Of the turn that was begun since, and the message it begins with.
            if part.turn.as_deref().is_some_and(|its| its != turn) && !part.written || part.what == What::Card && part.heard > when {
                self.parts.push(part);
            // The mod is at the next turn already, or tells of this one still
            // what comes of it alone.
            } else if part.began.is_some_and(|began| began > when) {
                if part.ahead() {
                    gone.push(part.id.clone());
                }
                part.told = 0;
                self.parts.push(part);
            } else if part.wordless.is_some() {
                self.parts.push(part);
            } else if part.ahead() && part.what != What::Card {
                let kind = match part.what {
                    What::Text => "text",
                    What::Thought => "thought",
                    _ => "",
                };
                if cut && !kind.is_empty() {
                    events.push(Event::Set(J::obj().with("id", part.id).with("kind", kind).with("text", part.text).with("turn", turn)));
                } else {
                    gone.push(part.id);
                }
            }
        }
        if !gone.is_empty() {
            events.push(Event::Gone(gone));
        }
        self.rows.retain(|row| row.wordless() && row.turn == turn);
        events
    }

    /// A turn begins at `when`: what answers a request of before it is none
    /// of its own, as what was written in another conversation before.
    pub fn starts(&mut self, when: f64) {
        self.ended = self.ended.max(when - 1.0);
    }

    /// What is written now is of the turn that is over, whatever the
    /// transcript says of when that was.
    pub fn rests(&mut self) {
        self.ended = self.ended.max(self.began.unwrap_or_default());
    }

    /// The transcript has what stands in the chat as item `id` now.
    pub fn stood(&mut self, id: &str) {
        self.parts.retain(|part| part.what != What::Card || part.id != id);
    }

    /// Nothing comes of `turn`, which began with item `message`: what was told
    /// of it.
    pub fn never(&mut self, turn: &str, message: &str) -> Vec<String> {
        self.stood(message);
        self.rests();
        self.goes(|part| part.what != What::Card && part.turn.as_deref().is_none_or(|its| its == turn))
    }

    /// Nobody tells of it any more: the items the transcript never had.
    pub fn forgotten(&mut self) -> Vec<String> {
        self.goes(|_| true)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::claude::iso_ms;
    use super::super::Transcript;
    use super::*;

    /// A chat as far as this needs one: its items in their order.
    #[derive(Default)]
    struct Chat(Vec<J>);

    impl Chat {
        fn at(&self, id: &str) -> Option<usize> {
            self.0.iter().position(|item| item.str("id") == Some(id))
        }

        fn takes(&mut self, events: Vec<Event>) {
            for event in events {
                match event {
                    Event::Set(mut item) => {
                        let ahead = item.remove(AHEAD_OF);
                        match self.at(item.str("id").unwrap()) {
                            Some(known) => self.0[known] = item,
                            None => {
                                let before = |of: J| self.at(of.as_str().unwrap()).expect("what it comes before is there");
                                self.0.insert(ahead.map_or(self.0.len(), before), item);
                            }
                        }
                    }
                    Event::Grow { id, text, .. } => {
                        let item = self.at(&id).expect("what grows is there");
                        let words = self.0[item].str("text").unwrap().to_owned() + &text;
                        self.0[item].set("text", words);
                    }
                    Event::Begins { .. } => {}
                    Event::Gone(ids) => self.0.retain(|item| !ids.iter().any(|id| [item.str("id"), item.str("turn")].contains(&Some(id)))),
                    other => panic!("{other:?}"),
                }
            }
        }

        /// The kind of each item, with its words: of a turn how it ended.
        fn shows(&self) -> Vec<(&str, &str)> {
            fn said(item: &J) -> (&str, &str) {
                (item.str("kind").unwrap(), ["text", "what", "end"].iter().find_map(|field| item.str(field)).unwrap_or_default())
            }
            self.0.iter().map(said).collect()
        }
    }

    fn at(second: f64) -> f64 {
        iso_ms("2026-12-26T19:00:00.000Z").unwrap() + second * 1000.0
    }

    /// Row `n` of a transcript, written in `second`: what the person said, a
    /// part of an answer, that a tool ran, or that the turn is over. Older
    /// ones do not say which part of the answer it is.
    fn row(n: usize, second: f64, what: &str, indexed: bool) -> String {
        let time = format!("2026-12-26T19:00:{second:06.3}Z");
        let (kind, rest) = what.split_once(' ').unwrap_or((what, ""));
        let (index, said) = rest.split_once(' ').unwrap_or((rest, ""));
        let part = |block: &str| {
            let index = if indexed { format!(r#""apiBlockIndex":{index},"#) } else { String::new() };
            format!(r#"{{"type":"assistant","uuid":"a{n}","timestamp":"{time}",{index}"message":{{"id":"m","content":[{block}],"stop_reason":null}}}}"#)
        };
        match kind {
            "person" => format!(r#"{{"type":"user","uuid":"u{n}","timestamp":"{time}","promptSource":"typed","message":{{"role":"user","content":"{rest}"}}}}"#),
            "thinks" => part(r#"{"type":"thinking","thinking":""}"#),
            "says" => part(&format!(r#"{{"type":"text","text":"{said}"}}"#)),
            "runs" => part(&format!(r#"{{"type":"tool_use","id":"{said}","name":"Bash","input":{{"command":"make {said}"}}}}"#)),
            "ran" => format!(r#"{{"type":"user","uuid":"r{n}","timestamp":"{time}","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{rest}","content":"ok"}}]}}}}"#),
            _ => format!(r#"{{"type":"system","subtype":"turn_duration","uuid":"s{n}","timestamp":"{time}","durationMs":10000}}"#),
        }
    }

    /// Every order in which what the transcript has and what the mod told
    /// can arrive, each of the two in its own order: at the end the chat is
    /// `whole`, and before that nothing in it is out of its place or there
    /// twice, but for words that nobody can know yet to be lost. The mod's
    /// lines come `late` seconds after they were said; one without pieces
    /// says that a request began, and one of `typed` what the person typed,
    /// which a `first typed` says before the transcript has it.
    fn is_one_chat(whole: &[(&str, &str)], lost: &str, rows: &[(f64, &str)], told: &[(f64, &str, &str)], late: f64, indexed: bool) {
        let lines: Vec<String> = rows.iter().enumerate().map(|(n, (second, what))| row(n, *second, what, indexed)).collect();
        let all = rows.len() + told.len();
        // As a message is typed the transcript is read, which has what was
        // written a while before it.
        let known = |order: u32| {
            let typed = (0..all).filter(|k| order >> k & 1 == 1).zip(told).filter(|(_, (_, request, _))| request.ends_with("typed"));
            typed.map(|(k, line)| (k - (order & ((1 << k) - 1)).count_ones() as usize, line)).all(|(read, (second, request, _))| {
                let (had, comes) = rows.split_at(read);
                comes.iter().all(|(at, _)| *at >= second - 1.0) && (*request == "typed" || had.iter().all(|(at, _)| at < second))
            })
        };
        for order in (0u32..1 << all).filter(|order| order.count_ones() as usize == told.len() && known(*order)) {
            let (mut reader, mut chat) = (Transcript::new("/tmp/orbit"), Chat::default());
            let (mut row, mut say, mut now) = (0, 0, 0.0f64);
            for k in 0..all {
                if order >> k & 1 == 0 {
                    now = now.max(rows[row].0);
                    reader.line(lines[row].as_bytes());
                    row += 1;
                } else {
                    let (second, request, pieces) = told[say];
                    now = now.max(second + late);
                    match (request, pieces) {
                        ("typed" | "first typed", words) => reader.typed_now(words, &[], at(second)),
                        (_, "") => reader.answers(request, at(second)),
                        _ => reader.flows(request, J::parse(pieces).unwrap().as_arr(), at(now)),
                    }
                    say += 1;
                }
                chat.takes(reader.take());
                let shows = chat.shows();
                let mut rest = whole.iter();
                let mut stands = shows.iter().filter(|(_, words)| lost.is_empty() || !lost.starts_with(words));
                assert!(stands.all(|(kind, words)| rest.any(|(is, said)| is == kind && said.starts_with(words))), "after {row} rows and {say} lines, in order {order:b}: {shows:#?}");
            }
            assert_eq!(chat.shows(), whole, "in order {order:b}");
        }
    }

    /// Words, a thought the transcript has without its words, two tools side
    /// by side and a second answer.
    #[test]
    fn whichever_is_first_with_it_the_chat_stands_as_claude_code_wrote_it() {
        let rows = [
            (0.0, "person Go"),
            (2.0, "thinks 0"),
            (3.0, "says 1 I split it."),
            (4.0, "runs 2 toolu_1"),
            (5.0, "runs 3 toolu_2"),
            (6.0, "ran toolu_1"),
            (9.0, "says 0 All of it passes."),
            (10.0, "over"),
        ];
        let told = [
            (1.0, "t.0", ""),
            (1.5, "t.0", r#"[[0,"Two parts.","thought"],[1,"I "]]"#),
            (3.0, "t.0", r#"[[1,"split it."],[2,{"id":"toolu_1","name":"Bash","input":{}}]]"#),
            (4.5, "t.0", r#"[[2,{"id":"toolu_1","name":"Bash","input":{"command":"make toolu_1"}}],[3,{"id":"toolu_2","name":"Bash","input":{"command":"make toolu_2"}}],[]]"#),
            (7.0, "t.1", ""),
            (8.0, "t.1", r#"[[0,"All of"]]"#),
            (9.0, "t.1", r#"[[0," it passes."],[]]"#),
        ];
        let whole = [("user", "Go"), ("turn", "done"), ("thought", "Two parts."), ("text", "I split it."), ("step", "make toolu_1"), ("step", "make toolu_2"), ("text", "All of it passes.")];
        for (late, indexed) in [(0.0, true), (0.0, false), (3.0, true)] {
            is_one_chat(&whole, "", &rows, &told, late, indexed);
        }
    }

    /// The person had written the next message already: its answer may be
    /// told before the turn before it is over in the transcript.
    #[test]
    fn what_answers_the_next_message_stands_under_that_one() {
        let rows = [(0.0, "person Go"), (2.0, "says 0 Done."), (3.0, "over"), (4.0, "person Go on"), (6.0, "says 0 Done with that."), (7.0, "over")];
        let told = [(1.0, "t.0", ""), (2.0, "t.0", r#"[[0,"Done."],[]]"#), (5.0, "u.0", ""), (6.0, "u.0", r#"[[0,"Done with"]]"#), (6.0, "u.0", r#"[[0," that."],[]]"#)];
        let whole = [("user", "Go"), ("turn", "done"), ("text", "Done."), ("user", "Go on"), ("turn", "done"), ("text", "Done with that.")];
        // Also where the first turn was never told to be over.
        let (open, ended) = ([&rows[..2], &rows[3..]].concat(), [&whole[..1], &[("turn", "unknown")], &whole[2..]].concat());
        for (late, indexed) in [(0.0, true), (0.0, false), (3.0, true)] {
            is_one_chat(&whole, "", &rows, &told, late, indexed);
            is_one_chat(&ended, "", &open, &told, late, indexed);
        }
    }

    /// Each message is told as it is typed, before the transcript has it and
    /// what is left of the turn before: that one is over by then.
    #[test]
    fn a_message_told_as_it_is_typed_stands_once_with_what_came_of_it() {
        let rows = [(0.0, "person Go"), (2.0, "says 0 Done."), (3.0, "over"), (4.0, "person Go on"), (5.0, "runs 0 toolu_1"), (6.0, "ran toolu_1"), (7.0, "over")];
        let told = [
            (0.0, "typed", "Go"),
            (1.0, "t.0", ""),
            (2.0, "t.0", r#"[[0,"Done."],[]]"#),
            (4.0, "typed", "Go on"),
            (4.5, "u.0", ""),
            (5.0, "u.0", r#"[[0,{"id":"toolu_1","name":"Bash","input":{"command":"make toolu_1"}}],[]]"#),
        ];
        let whole = [("user", "Go"), ("turn", "done"), ("text", "Done."), ("user", "Go on"), ("turn", "done"), ("step", "make toolu_1")];
        // Also where the transcript never says so.
        let open = [&rows[..2], &rows[3..]].concat();
        let first = told.map(|(second, request, pieces)| (second, if request == "typed" { "first typed" } else { request }, pieces));
        for (late, indexed) in [(0.0, true), (0.0, false), (3.0, true)] {
            is_one_chat(&whole, "", &rows, &told, late, indexed);
            is_one_chat(&whole, "", &open, &first, late, indexed);
        }
    }

    /// An answer that was lost on its way, whether it is asked for once more
    /// or written anew, is not there in the end.
    #[test]
    fn what_was_lost_on_its_way_goes_in_whatever_order_it_comes() {
        let rows = [(0.0, "person Go"), (6.0, "says 0 One and all."), (7.0, "runs 1 toolu_1"), (9.0, "says 0 Two."), (10.0, "over")];
        let whole = [("user", "Go"), ("turn", "done"), ("text", "One and all."), ("step", "make toolu_1"), ("text", "Two.")];
        let then = [(6.0, r#"[[0,"One and"]]"#), (7.0, r#"[[0," all."],[1,{"id":"toolu_1","name":"Bash","input":{"command":"make toolu_1"}}],[]]"#)];
        let last = [(8.0, "t.2", ""), (9.0, "t.2", r#"[[0,"Two."],[]]"#)];
        let lost = (2.0, "t.0", r#"[[0,"Perhaps"],[1,"Perhaps not"]]"#);
        let asked = [&[(1.0, "t.0", ""), lost, (4.0, "t.1", "")][..], &then.map(|(second, pieces)| (second, "t.1", pieces)), &last].concat();
        let anew = [&[(1.0, "t.0", ""), lost][..], &then.map(|(second, pieces)| (second, "t.0", pieces)), &last].concat();
        for (late, indexed) in [(0.0, true), (0.0, false), (3.0, true)] {
            is_one_chat(&whole, "Perhaps not", &rows, &asked, late, indexed);
            is_one_chat(&whole, "Perhaps not", &rows, &anew, late, indexed);
        }
    }
}
