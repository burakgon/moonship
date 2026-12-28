//! What Claude Code asks, as Moonship's mod hears it (0.52): all of its
//! questions at once, whole, on one card, where the screen shows one after
//! another and not everything of each. They stand in the Terminal, too, and
//! the first answer counts: one given here goes over the line to the mod and
//! takes the dialog away, one given there closes the card with what was
//! chosen. The screen is not read for the same meanwhile. Without the mod, or
//! with one of before, it is (`asked`). A plan is read off the screen, and
//! started on by its dialog's keys, which say what Claude Code may do then: over
//! the line it is sent back, with what to change in it.
use super::*;
use crate::chat::drive::claude::questions;
use crate::chat::drive::transcript::instead;

/// How long the mod may take over an answer: it has it at once, unless Claude
/// Code is stopped.
const TAKES: Duration = Duration::from_secs(3);
/// How long Claude Code may rest over a question before that is over, though
/// nobody said how: the word of it comes a moment later.
const RESTS: Duration = Duration::from_secs(2);
/// How many of those that are over are remembered.
const OVER: usize = 32;

const THERE: &str = "Terminal answered it already.";
const UNHEARD: &str = "Claude Code did not take the answer.";

#[derive(Debug, Default)]
pub(super) struct Raced {
    open: Vec<Open>,
    /// The cards that are over, by their ids: what the record tells of each
    /// later is known.
    over: VecDeque<String>,
    /// The Status report under which the last one ended: what it says is asked
    /// is answered, until there is another.
    past: Option<u64>,
    /// The plan that stands there to be started on: the id of its call, and all
    /// of it.
    plan: Option<(String, String)>,
}

#[derive(Debug)]
struct Open {
    /// The id of its call, and what Claude gave with that.
    id: String,
    asks: J,
    card: J,
    /// An answer from here of which nobody knows whether it went.
    given: Option<J>,
    /// Whether the Status told that it asks, and since when it says that
    /// Claude Code rests.
    seen: bool,
    rests: Option<Instant>,
}

impl Raced {
    pub(super) fn asks(&self) -> bool {
        !self.open.is_empty()
    }

    fn ends(&mut self, at: usize, report: u64) -> Open {
        let open = self.open.remove(at);
        self.over.push_back(open.card.str("id").unwrap_or_default().to_owned());
        if self.over.len() > OVER {
            self.over.pop_front();
        }
        self.past = Some(report);
        open
    }
}

impl Follow {
    /// Whether what the Status says is asked is the mod's to tell, and the
    /// screen is let be: it stands on a card of its, was answered a moment
    /// ago, or may come yet, as right after that report. A permission and a
    /// plan are read off the screen.
    pub(super) fn is_raced(&self) -> bool {
        let comes = || self.told.kind == "question" && self.line.may("answer") && self.held.is_some_and(|until| Instant::now() < until);
        !matches!((self.told.kind.as_str(), self.told.message.as_str()), ("permission", _) | (_, "approve plan")) && (self.raced.asks() || self.is_answered() || comes())
    }

    /// Whether all the Status says is asked has its answer, which it does not
    /// know yet.
    pub(super) fn is_answered(&self) -> bool {
        !self.raced.asks() && self.raced.past == Some(self.told.reports) && self.told.kind != "permission"
    }

    /// The mod heard Claude ask.
    pub(super) fn is_asked(&mut self, said: &J) {
        let Some(id) = said.str("question").filter(|id| !self.raced.open.iter().any(|open| open.id == *id)) else { return };
        if let Some(plan) = said.str("plan") {
            self.raced.plan = Some((id.to_owned(), plan.to_owned()));
            return;
        }
        // What was written before it stands before it.
        self.grow();
        // The screen told of it before the mod was there.
        if self.told.kind != "permission"
            && let Some(card) = self.card.take()
        {
            self.events.push(Event::Gone(card.str("id").map(str::to_owned).into_iter().collect()));
        }
        (self.held, self.shown, self.looking) = (None, None, None);
        let mut card = J::obj().with("id", format!("asked-{id}")).with("kind", "ask").with("state", "open");
        if let Some(turn) = self.reader.turn() {
            card.set("turn", turn);
        }
        if let Some((step, does)) = said.str("agent").and_then(|agent| self.step_of(agent)) {
            card.set("in", step);
            card.set("why", super::allows::for_a_sub_agent(&does));
        }
        let card = questions::card(card, said);
        self.stands(&card);
        self.events.push(Event::Set(card.clone()));
        let asks = J::obj().with("questions", J::Arr(said.arr("questions").to_vec()));
        self.raced.open.push(Open { id: id.to_owned(), asks, card, given: None, seen: self.told.status == "blocked", rests: None });
    }

    /// The step a sub-agent works on and what that is, by the note Claude Code
    /// keeps beside that one's own record.
    pub(super) fn step_of(&self, agent: &str) -> Option<(String, String)> {
        let plain = agent.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        let note = self.path.as_ref().filter(|_| plain)?.with_extension("").join("subagents").join(format!("agent-{agent}.meta.json"));
        let note = J::parse_agent(&std::fs::read_to_string(note).ok()?)?;
        Some((note.str("toolUseId")?.to_owned(), note.str("description").unwrap_or_default().trim().to_owned()))
    }

    /// The mod told how one ended: answered there, with what was chosen, or
    /// passed over by an Esc or a stop.
    pub(super) fn is_over(&mut self, said: &J) {
        self.raced.plan = self.raced.plan.take().filter(|(id, _)| Some(id.as_str()) != said.str("over"));
        let Some(at) = self.raced.open.iter().position(|open| Some(open.id.as_str()) == said.str("over")) else { return };
        let Open { asks, card, given, .. } = self.raced.ends(at, self.told.reports);
        let there = said.get("answers").and_then(|answers| {
            let told = asks.with("answers", answers.clone()).with("annotations", said.get("annotations").cloned().unwrap_or_default());
            questions::answered_card(card.clone(), &told)
        });
        self.events.push(Event::Set(match (there, given) {
            (Some(there), _) => by_terminal(there),
            // One given here that was taken later than anybody waited.
            (None, Some(given)) if said.str("by") == Some("chat") => card.with("state", "answered").with("answer", given),
            _ => card.with("state", "gone"),
        }));
    }

    /// The Status was told, and whether it `asks`: once Claude Code rests over
    /// a question, that is over.
    pub(super) fn raced_with(&mut self, asks: bool) {
        let (now, rests) = (Instant::now(), !self.told.works());
        for open in &mut self.raced.open {
            open.seen |= asks;
            open.rests = open.rests.or(Some(now)).filter(|_| open.seen && rests);
        }
        while let Some(at) = self.raced.open.iter().position(|open| open.rests.is_some_and(|since| now >= since + RESTS)) {
            let card = self.raced.ends(at, self.told.reports).card;
            self.events.push(Event::Set(card.with("state", "gone")));
        }
    }

    /// The line to the mod is gone, or the conversation: nobody hears an
    /// answer over it. What stands in the Terminal still is read off its
    /// screen from now on.
    pub(super) fn none_raced(&mut self) {
        while self.raced.asks() {
            let card = self.raced.ends(0, self.told.reports).card;
            self.events.push(Event::Set(card.with("state", "gone")));
            self.held = Some(Instant::now() + HELD);
        }
        (self.raced.past, self.raced.plan) = (None, None);
    }

    /// Whether the record's `item` is of a question whose card is told
    /// already. One that is open is over with it.
    pub(super) fn raced_told(&mut self, item: &J) -> bool {
        let id = item.str("id").unwrap_or_default();
        if let Some(at) = self.raced.open.iter().position(|open| open.card.str("id") == Some(id)) {
            let card = self.raced.ends(at, self.told.reports).card;
            let there = card.with("state", "answered").with("answer", item.get("answer").cloned().unwrap_or_default());
            self.events.push(Event::Set(by_terminal(there)));
            return true;
        }
        self.raced.over.iter().any(|over| over == id)
    }

    /// Sends the plan `on` the card back over the line, with `words` that say
    /// what to change in it: its dialog goes, and Claude plans on. False where
    /// nobody heard that, or another one stands there: it is for the keys then.
    pub(super) fn sends_back(&mut self, on: &str, words: &str) -> bool {
        let Some((id, _)) = self.raced.plan.clone().filter(|(_, plan)| plan.trim() == on.trim()) else { return false };
        let asked = self.line.ask(J::obj().with("do", "answer").with("id", id).with("words", instead(words)), TAKES);
        let took = asked.and_then(|asked| self.line.answer_to(asked, TAKES + STEP));
        self.mod_said(Instant::now());
        matches!(took, Some(Ok(J::Bool(true))))
    }

    /// Which of them is on the card `ask`.
    pub(super) fn raced_as(&self, ask: &J) -> Option<usize> {
        self.raced.open.iter().position(|open| open.card.str("id") == ask.str("id"))
    }

    /// A client's answer to the one at `at`: over the line or not at all,
    /// whatever the screen shows.
    pub(super) fn gives(&mut self, at: usize, ask: &J, answer: &J) -> Result<bool, String> {
        let open = &mut self.raced.open[at];
        let said = questions::said(&open.asks, answer);
        let of = |what: &str| said.get(what).cloned().unwrap_or_else(J::obj);
        let result = open.asks.clone().with("answers", of("answers")).with("annotations", of("annotations"));
        let asked = self.line.ask(J::obj().with("do", "answer").with("id", open.id.as_str()).with("result", result), TAKES).ok_or(UNHEARD)?;
        open.given = Some(answer.clone());
        let took = self.line.answer_to(asked, TAKES + STEP);
        let taken = matches!(took, Some(Ok(J::Bool(true))));
        if taken {
            self.raced.ends(at, self.told.reports);
        }
        // What else came meanwhile, as how it ended there.
        self.mod_said(Instant::now());
        match took {
            _ if taken => self.say_after(ask, answer),
            Some(Ok(_)) => Err(THERE.into()),
            _ => Err(UNHEARD.into()),
        }
    }
}

/// A card whose answer was given at the dialog.
fn by_terminal(card: J) -> J {
    let answer = card.get("answer").cloned().unwrap_or_else(J::obj);
    card.with("answer", answer.with("by", "Terminal"))
}

#[cfg(test)]
mod tests {
    use super::super::chosen::tests::follow;
    use super::*;

    const ASKED: &str = r#""questions":[{"question":"Which one?","header":"One","options":[{"label":"A"},{"label":"B"}]},{"question":"When?","options":[{"label":"Now"}]}]"#;

    fn asks(reader: &mut Follow, id: &str, more: &str) {
        reader.is_asked(&J::parse(&format!(r#"{{"question":"{id}",{ASKED}{more}}}"#)).unwrap());
    }

    fn over(reader: &mut Follow, said: &str) {
        reader.is_over(&J::parse(said).unwrap());
    }

    /// Each card that was told: its id, what became of it, and the answer.
    fn told(reader: &mut Follow) -> Vec<(String, String, String)> {
        let card = |event| match event {
            Event::Set(item) => {
                let of = |name: &str| item.str(name).unwrap_or_default().to_owned();
                Some((of("id"), of("state"), item.get("answer").map(J::text).unwrap_or_default()))
            }
            Event::Gone(ids) => Some((ids.concat(), "taken away".to_owned(), String::new())),
            _ => None,
        };
        reader.events.drain(..).filter_map(card).collect()
    }

    fn is(id: &str, state: &str, answer: &str) -> (String, String, String) {
        (id.to_owned(), state.to_owned(), answer.to_owned())
    }

    #[test]
    fn one_that_is_over_in_the_terminal_says_what_was_chosen_there_or_goes() {
        let mut reader = follow();
        // The card that the screen gave before the mod spoke gives way.
        reader.card = Some(J::obj().with("id", "ask-1"));
        asks(&mut reader, "toolu_1", "");
        asks(&mut reader, "toolu_1", "");
        assert_eq!(told(&mut reader), [is("ask-1", "taken away", ""), is("asked-toolu_1", "open", "")]);
        assert!(reader.card.is_none() && reader.is_raced() && !reader.is_answered());
        over(&mut reader, r#"{"over":"toolu_9","answers":{}}"#);
        assert!(told(&mut reader).is_empty());
        over(&mut reader, r#"{"over":"toolu_1","answers":{"Which one?":"B","When?":"at noon"},"annotations":{"Which one?":{"notes":"the newer"}}}"#);
        assert_eq!(told(&mut reader), [is("asked-toolu_1", "answered", r#"{"answers":{"q1":["choice-2"],"q2":["at noon"]},"notes":{"q1":"the newer"},"by":"Terminal"}"#)]);
        // The record tells of it, too; and the Status still says that it asks.
        let written = J::obj().with("id", "asked-toolu_1").with("kind", "ask").with("answer", J::obj());
        assert!(reader.raced_told(&written) && told(&mut reader).is_empty());
        assert!(reader.is_raced() && reader.is_answered());
        reader.told.reports += 1;
        assert!(!reader.is_raced() && !reader.is_answered());
        // An Esc there leaves nothing behind.
        asks(&mut reader, "toolu_2", "");
        over(&mut reader, r#"{"over":"toolu_2","gone":true}"#);
        assert_eq!(told(&mut reader), [is("asked-toolu_2", "open", ""), is("asked-toolu_2", "gone", "")]);
        // One of which only the record tells how it ended; none of the mod's.
        asks(&mut reader, "toolu_3", "");
        told(&mut reader);
        assert!(reader.raced_told(&J::obj().with("id", "asked-toolu_3").with("answer", J::obj().with("answers", J::obj().with("q1", J::Arr(vec!["choice-1".into()]))))));
        assert_eq!(told(&mut reader), [is("asked-toolu_3", "answered", r#"{"answers":{"q1":["choice-1"]},"by":"Terminal"}"#)]);
        assert!(!reader.raced_told(&J::obj().with("id", "asked-toolu_4")));
    }

    #[test]
    fn a_sub_agents_question_says_whose_it_is() {
        let folder = std::env::temp_dir().join(format!("ms-raced-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("one/subagents")).unwrap();
        std::fs::write(folder.join("one/subagents/agent-a1.meta.json"), r#"{"agentType":"tester","description":"Look at the tests","toolUseId":"toolu_7"}"#).unwrap();
        std::fs::write(folder.join("one.jsonl"), "").unwrap();
        let mut reader = follow();
        reader.path = Some(folder.join("one.jsonl"));
        for (agent, whose) in [("a1", (Some("toolu_7"), Some("For a sub-agent: Look at the tests"))), ("../a1", (None, None)), ("a2", (None, None))] {
            asks(&mut reader, &format!("of-{}", agent.replace("../", "up-")), &format!(r#","agent":"{agent}""#));
            let Some(Event::Set(card)) = reader.events.pop() else { panic!("no card") };
            assert_eq!((card.str("in"), card.str("why")), whose, "{agent}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// The word of how one ended may never come, as where the mod was made
    /// anew meanwhile: once Claude Code rests over it, it is over. What it
    /// does beside it says nothing.
    #[test]
    fn one_goes_once_claude_code_rests_over_it_and_not_while_it_works() {
        let mut reader = follow();
        asks(&mut reader, "toolu_1", "");
        told(&mut reader);
        let mut says = |status: &str, since: Duration| {
            reader.told.status = status.to_owned();
            if let Some(open) = reader.raced.open.first_mut() {
                open.rests = open.rests.and_then(|at| at.checked_sub(since));
            }
            reader.raced_with(status == "blocked");
            told(&mut reader)
        };
        // Its Status is a moment behind.
        assert!(says("done", RESTS).is_empty());
        assert!(says("blocked", RESTS).is_empty());
        assert!(says("working", RESTS).is_empty());
        assert!(says("done", RESTS).is_empty(), "it rests only now");
        assert!(says("working", RESTS).is_empty());
        assert!(says("done", RESTS).is_empty());
        assert_eq!(says("done", RESTS), [is("asked-toolu_1", "gone", "")]);
    }

    /// Nobody hears an answer any more: the dialog that stands there still is
    /// read off its screen.
    #[test]
    fn with_the_line_gone_the_screen_is_asked_again() {
        let mut reader = follow();
        reader.told.status = "blocked".into();
        reader.told.kind = "question".into();
        asks(&mut reader, "toolu_1", "");
        told(&mut reader);
        let card = J::obj().with("id", "asked-toolu_1");
        assert_eq!(reader.raced_as(&card), Some(0));
        let answer = J::obj().with("answers", J::obj().with("q1", J::Arr(vec!["choice-1".into()])));
        assert_eq!(reader.gives(0, &card, &answer).unwrap_err(), UNHEARD);
        assert_eq!((told(&mut reader).len(), reader.raced.open[0].given.is_none()), (0, true), "it was never sent");
        reader.none_raced();
        assert_eq!(told(&mut reader), [is("asked-toolu_1", "gone", "")]);
        assert!(!reader.is_raced() && reader.held.is_some() && reader.raced_as(&card).is_none());
    }

    /// The mod tells which plan stands there: that makes no card, and one that
    /// is over, or another than the card's, is not sent back over the line.
    #[test]
    fn a_plan_has_its_card_from_the_screen_and_is_sent_back_as_the_one_it_is() {
        let mut reader = follow();
        let asks = |reader: &mut Follow, id: &str, plan: &str| reader.is_asked(&J::obj().with("question", id).with("plan", plan));
        asks(&mut reader, "toolu_1", "# Look\n");
        assert!(told(&mut reader).is_empty() && !reader.raced.asks());
        assert_eq!(reader.raced.plan, Some(("toolu_1".to_owned(), "# Look\n".to_owned())));
        // Nobody is at the line here.
        assert!(!reader.sends_back("# Look", "Sooner") && !reader.sends_back("# Another", "Sooner"));
        over(&mut reader, r#"{"over":"toolu_2","gone":true}"#);
        assert!(reader.raced.plan.is_some());
        over(&mut reader, r#"{"over":"toolu_1","gone":true}"#);
        assert!(reader.raced.plan.is_none() && told(&mut reader).is_empty());
        asks(&mut reader, "toolu_3", "# Look\n");
        reader.none_raced();
        assert!(reader.raced.plan.is_none() && reader.held.is_none());
        // As Claude Code says itself what the person said at its dialog.
        assert_eq!(instead("Sooner"), "The user doesn't want to proceed with this tool use. To tell you how to proceed, the user said:\nSooner");
    }

    /// What a permission or a plan asks is on the screen alone, also while a
    /// sub-agent's question stands beside it.
    #[test]
    fn a_permission_and_a_plan_are_read_off_the_screen() {
        let mut reader = follow();
        asks(&mut reader, "toolu_1", "");
        for (kind, message, raced) in [("question", "", true), ("permission", "", false), ("permission", "approve plan", false), ("", "approve plan", false), ("", "", true)] {
            (reader.told.kind, reader.told.message) = (kind.into(), message.into());
            assert_eq!(reader.is_raced(), raced, "{kind} {message}");
        }
    }
}
