//! The line at the end of a chat that says what its agent does now, and since
//! when, as its program tells it (0.48). The row of a step that goes on says
//! the same: where that is the last, it is the line.

use super::feed::{Body, Built, Row, took};
use super::model::{Conversation, Item};

/// As high as what stands under an answer, and as far from it: that takes its
/// place as the turn ends.
const HIGH: f64 = 24.;
const APART: f64 = 4.;

/// What a program says of an agent at work of which it knows no more.
const WORKS: &str = "Working";

/// The time since `since` in words, once there is some.
pub(super) fn time(since: Option<f64>, now: f64) -> Option<String> {
    since.map(|since| now - since).filter(|time| *time >= 1000.).map(took)
}

impl Conversation {
    /// Whether item `id` is what the agent does now.
    pub(super) fn does_now(&self, id: &str) -> bool {
        self.state.get("now").is_some_and(|now| now.str("item") == Some(id))
    }

    /// That the agent waits for its sub-agents, in words, and since when,
    /// where that is all that goes on.
    pub(super) fn waits(&self) -> Option<(&str, Option<String>)> {
        let now = self.state.get("now").filter(|now| now.get("agents").is_some())?;
        Some((now.str("text")?, time(now.num("since"), self.now())))
    }

    /// Since when a step goes on: by its own word, where that can be
    /// believed, by the state's, else since this window saw it begin.
    pub(super) fn since(&self, item: &Item, now: f64) -> Option<f64> {
        let turn = item.turn.as_deref().and_then(|turn| self.get(turn)).and_then(|turn| turn.j.num("began"));
        let own = item.j.num("began").filter(|began| *began <= now && turn.is_none_or(|turn| *began >= turn - 1000.));
        let told = || self.state.get("now").filter(|_| self.does_now(&item.id)).and_then(|now| now.num("since"));
        own.or_else(told).or_else(|| self.doing_since.get(&item.id).copied())
    }
}

/// Puts the line at the end of the rows of a column `width` wide. `chip`: the
/// one over the field says that it waits for its sub-agents.
pub(super) fn say(conv: &Conversation, built: &mut Built, width: f64, now: f64, chip: bool) {
    let Some((told, text)) = conv.state.get("now").and_then(|told| Some((told, told.str("text")?))) else { return };
    // The line over the field says it, with what helps.
    if chip && told.get("agents").is_some() || conv.unheard() {
        return;
    }
    let last = built.rows.last();
    // The step or the thought it speaks of, or what a sub-agent does in that,
    // says it.
    let says = |row: &&Row| {
        let of = conv.get(&row.id).and_then(|item| item.inside.as_deref()).unwrap_or(&row.id);
        told.str("item") == Some(of) && matches!(row.body, Body::Step { .. } | Body::Box { .. } | Body::Now { .. } | Body::Thought { .. })
    };
    let since_said = built.rows.iter().rev().take_while(|row| !matches!(row.body, Body::Text { .. } | Body::Bubble { .. }) || row.reports());
    let spins = |row: &Row| matches!(row.body, Body::Step { spins: true, .. });
    if let Some(row) = since_said.clone().find(says) {
        // Under a step the place of the line stays, so that nothing moves as
        // it comes between one and the next.
        if matches!(row.body, Body::Step { .. } | Body::Box { .. }) {
            built.height += APART + HIGH;
        }
        return;
    }
    // That it works is told where what works is in sight, and while no turn
    // runs it is that alone which works.
    if text == WORKS && (since_said.clone().any(spins) || conv.running().is_none() && (chip || built.rows.iter().any(spins))) {
        return;
    }
    let y = built.height
        + match last.map(|row| &row.body) {
            None => 0.,
            // As far from a message as the first step under it.
            Some(Body::Bubble { .. } | Body::Files { .. } | Body::Film(_)) => 14.,
            Some(Body::Divider { .. } | Body::From { .. } | Body::Unloaded) => 10.,
            Some(_) => APART,
        };
    // Until it tries again, how long that is; else for how long it does it.
    let left = told.num("until").map(|until| until - now).filter(|left| *left > 0.);
    let time = left.map(|left| format!("in {}", took((left / 1000.).ceil() * 1000.))).or_else(|| time(told.num("since"), now));
    let body = Body::Now { text: text.to_owned(), time, opens: None };
    built.rows.push(Row { id: "now".into(), part: 0, y, height: HIGH, x: 0., width, body, act: None, lay: None });
    built.height = y + HIGH;
}

#[cfg(test)]
mod tests {
    use super::super::feed::{Cache, Opened, build, words};
    use super::*;
    use crate::chat::js::J;
    use crate::settings::Steps;

    #[test]
    fn a_chat_ends_with_what_its_agent_does_now_once() {
        const TURN: &str = r#"{"id":"t","kind":"turn","at":1,"began":1000}"#;
        const STEP: &str = r#"{"id":"s","kind":"step","turn":"t","at":3,"verb":"read","title":"Reading","what":"a.rs","state":"doing"}"#;
        const TEXT: &str = r#"{"id":"x","kind":"text","turn":"t","at":2,"text":"I look.","open":true}"#;
        const THOUGHT: &str = r#"{"id":"h","kind":"thought","turn":"t","at":4,"text":"","open":true}"#;
        let shown = |items: &[&str], state: &str, shows: Steps| {
            let mut conv = Conversation::default();
            conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{}],"state":{state}}}"#, items.join(","))).unwrap());
            let mut built = build(&conv, &mut Cache::default(), &Opened { shows, ..Opened::default() }, 600., 13_000.);
            let high = built.height;
            say(&conv, &mut built, 600., 13_000., true);
            assert!(built.rows.last().is_none_or(|row| row.y + row.height <= built.height) && built.height >= high);
            built.rows.iter().map(words).collect::<Vec<_>>()
        };
        let state = |now: &str| format!(r#"{{"phase":"working","now":{now}}}"#);
        assert_eq!(shown(&[TURN], &state(r#"{"text":"Waiting for Claude","since":12800}"#), Steps::Everything), ["Waiting for Claude"]);
        assert_eq!(shown(&[TURN, TEXT], &state(r#"{"text":"Writing","since":9000}"#), Steps::Everything), ["I look.", "Writing 4 s"]);
        // The step says it itself where it is in sight, and the turn for how
        // long it has worked.
        let reads = state(r#"{"text":"Reading a.rs","since":8000,"item":"s"}"#);
        assert_eq!(shown(&[TURN, TEXT, STEP], &reads, Steps::Everything), ["Working for 12 s", "I look.", "Reading a.rs 5 s"]);
        assert_eq!(shown(&[TURN, TEXT, STEP], &reads, Steps::Messages), ["I look.", "Reading a.rs 5 s"]);
        assert_eq!(shown(&[TURN, STEP], &state(r#"{"text":"Stopping…"}"#), Steps::Everything), ["Working for 12 s", "Reading a.rs", "Stopping…"]);
        // A thought with no words yet, and one that has some.
        let thinks = state(r#"{"text":"Thinking","since":11000,"item":"h"}"#);
        assert_eq!(shown(&[TURN, THOUGHT], &thinks, Steps::Everything), ["Thinking 2 s"]);
        let words = THOUGHT.replace(r#""text":"""#, r#""text":"Hm.""#);
        assert_eq!(shown(&[TURN, &words], &thinks, Steps::Everything), ["Thinking 2 s"]);
        assert_eq!(shown(&[TURN, &words], &thinks, Steps::Messages), ["Thinking 2 s"]);
        assert_eq!(shown(&[TURN], &state(r#"{"text":"Trying again","since":9000,"until":24500}"#), Steps::Everything), ["Trying again in 12 s"]);
        // For its agents it waits in the chip over the field.
        assert_eq!(shown(&[TURN, TEXT], &state(r#"{"text":"Waiting for 2 agents","since":9000,"agents":2}"#), Steps::Everything), ["I look."]);
        // An older program tells none.
        assert_eq!(shown(&[TURN, TEXT], r#"{"phase":"working"}"#, Steps::Everything), ["I look."]);
        // One that says no more than that it works says it once.
        let works = state(r#"{"text":"Working","since":9000}"#);
        assert_eq!(shown(&[TURN, TEXT, STEP], &works, Steps::Everything), ["Working for 12 s", "I look.", "Reading a.rs"]);
        assert_eq!(shown(&[TURN, STEP, &TEXT.replace(r#""at":2"#, r#""at":4"#)], &works, Steps::Everything).last().map(String::as_str), Some("Working 4 s"));
        // With no turn that runs its sub-agents work, and the chip says that.
        let over = TURN.replace(r#""began":1000"#, r#""began":1000,"ms":2000,"end":"done""#);
        let said = shown(&[&over, TEXT], &works, Steps::Everything);
        assert!(said[0] == "I look." && !said.iter().any(|said| said.starts_with("Working")), "{said:?}");
    }

    #[test]
    fn nothing_moves_as_the_line_comes_between_one_step_and_the_next() {
        let high = |steps: &str, now: &str| {
            let mut conv = Conversation::default();
            conv.apply(&J::parse(&format!(r#"{{"n":1,"set":[{{"id":"t","kind":"turn","at":1,"began":1000}},{steps}],"state":{{"phase":"working","now":{now}}}}}"#)).unwrap());
            let mut built = build(&conv, &mut Cache::default(), &Opened::default(), 600., 13_000.);
            say(&conv, &mut built, 600., 13_000., false);
            built.height
        };
        let step = |id: &str, at: u8, state: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t","at":{at},"verb":"read","title":"Read","what":"{id}.rs","state":"{state}"}}"#);
        let (one, two) = (step("a", 2, "done"), step("b", 3, "doing"));
        let goes_on = high(&[one.clone(), two].join(","), r#"{"text":"Reading b.rs","since":9000,"item":"b"}"#);
        assert_eq!(goes_on, high(&[one, step("b", 3, "done")].join(","), r#"{"text":"Thinking","since":9000}"#));
    }
}
