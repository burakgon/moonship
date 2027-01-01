//! What a waiting message goes with (0.52): the model, the effort and what
//! the agent may do unasked, where its person chose others for it than the
//! conversation has. The agent takes each right before the message goes, as
//! it takes a choice from the field, and it holds from then on, as that one
//! does. A message never goes with another than was chosen: where one is not
//! to be had it waits, those behind it with it, and it is said why.

use super::{Driver, J, Talk, Who};
use crate::chat::drive::open::{self, Refusal};
use crate::models::{effort_label_of, levels_told};
use std::time::{Duration, Instant};

/// What is chosen for one message, in the order the agent is asked in: how
/// hard it thinks is one of the levels of its model.
const CHOICES: [&str; 3] = ["model", "effort", "mode"];
/// After so long it is asked again, where it worked or asked something.
const AGAIN: Duration = Duration::from_secs(1);
/// How long an agent in a Terminal may take for one of them.
const MOST: Duration = Duration::from_secs(30);

/// Why another is not sent now while the agent takes what the next goes with.
const A_MOMENT: &str = "A moment: what the message before it goes with is still being chosen.";
/// What a program in a Terminal hears that would choose for the agent.
const BY_A_PERSON: &str = "Moonship cannot tell a person from a program inside a Terminal, so nothing there can choose a model or what an agent may do.";

/// How far the agent is with what the next message goes with.
#[derive(Debug, Default)]
pub(super) struct GoesWith {
    /// The message, and which of its choices the agent has.
    of: String,
    taken: Vec<&'static str>,
    /// The one it is asked for now, by the key it answers with.
    asked: Option<Asked>,
    /// It is asked nothing before then.
    again: Option<Instant>,
    /// The message for which the queue is held, and in which words.
    held: Option<(String, String)>,
    keys: u64,
}

#[derive(Debug)]
struct Asked {
    key: String,
    of: String,
    id: &'static str,
    until: Instant,
}

impl GoesWith {
    pub(super) fn wake(&self) -> Option<Instant> {
        self.again.into_iter().chain(self.asked.as_ref().map(|asked| asked.until)).min()
    }

    /// Whether the next message waits for one of them: what is sent
    /// meanwhile comes after it.
    pub(super) fn busy(&self) -> bool {
        self.asked.is_some() || self.again.is_some()
    }

    /// Nothing is held any more, whatever held it.
    pub(super) fn let_go(&mut self) {
        (self.held, self.again) = (None, None);
    }
}

/// What a message that waits goes with, by its item.
fn of_item(item: &J) -> &[J] {
    item.arr("options")
}

/// What of `options` is called `id`.
fn choice<'a>(options: &'a [J], id: &str) -> Option<&'a J> {
    options.iter().find(|one| one.str("id") == Some(id))
}

/// Its choices in words: "Opus · High".
pub(super) fn named(options: &[J]) -> String {
    options.iter().filter_map(|one| one.str("shown").or(one.str("value"))).collect::<Vec<_>>().join(" · ")
}

impl Talk {
    /// What the message of `request` is to go with, as its item keeps it,
    /// with the name of each; or why it cannot. Only its person chooses that.
    pub(super) fn choices_of(&self, who: &Who, request: &J) -> Result<Vec<J>, String> {
        let asked = request.arr("options");
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        if who.inside || who.at_reset() || request.get("task").is_some() {
            return Err(BY_A_PERSON.into());
        }
        if self.helper {
            return Err("A Helper keeps the model it was opened with.".into());
        }
        if asked.iter().any(|one| !one.str("id").is_some_and(|id| CHOICES.contains(&id))) {
            return Err("This agent has no such option.".into());
        }
        let before = self.model_by_then(request.str("id"));
        let model = choice(asked, "model").and_then(|one| one.str("value")).or(before.as_deref());
        let named = CHOICES.iter().filter_map(|id| Some((*id, choice(asked, id)?.str("value").unwrap_or_default())));
        named.map(|(id, value)| Ok(J::obj().with("id", id).with("value", value).with("shown", self.choice_name(id, value, model)?))).collect()
    }

    /// The model that is chosen by one of those that wait before the message
    /// `id`, or before one that comes behind them all.
    fn model_by_then(&self, id: Option<&str>) -> Option<String> {
        let queue = self.queue();
        let before = queue.iter().take_while(|other| Some(other.as_str()) != id);
        before.filter_map(|other| choice(of_item(self.memory(other)?), "model")?.str("value")).last().map(str::to_owned)
    }

    /// The name of the choice `value` of the option `id`, or why it cannot be
    /// had: an effort is one of those of the `model` that holds by then,
    /// where that is another than now.
    fn choice_name(&self, id: &str, value: &str, model: Option<&str>) -> Result<String, String> {
        const NONE: &str = "That is not one of the choices.";
        let option = |id: &str| choice(self.told.arr("options"), id);
        let effort = || effort_label_of(self.head.str("agent").unwrap_or_default(), value);
        if id == "effort"
            && let Some(models) = option("model")
            && let Some(levels) = model.filter(|model| models.str("value") != Some(model)).and_then(|model| levels_told(models, model))
        {
            return if levels.iter().any(|level| level.as_str() == Some(value)) { Ok(effort()) } else { Err(NONE.into()) };
        }
        let option = option(id).ok_or("This agent has no such option.")?;
        // One that told of none takes what a start of it offers.
        if option.arr("choices").is_empty() && !option.flag("locked") && !value.is_empty() {
            return Ok(if id == "effort" { effort() } else { value.to_owned() });
        }
        let row = choice(option.arr("choices"), value).ok_or(NONE)?;
        match row.str("why") {
            Some(why) => Err(why.to_owned()),
            None => Ok(row.str("name").unwrap_or(value).to_owned()),
        }
    }

    /// Whether a waiting message can go with a model, an effort or
    /// permissions of its own: its agent lets one be chosen here.
    pub(super) fn goes_with_its_own(&self) -> bool {
        !self.helper && !self.in_terminal() && self.told.arr("options").iter().any(|o| o.str("id").is_some_and(|id| CHOICES.contains(&id)) && !o.flag("locked") && !o.arr("choices").is_empty())
    }

    /// Whether the waiting message `id` has what it goes with.
    pub(super) fn has_its_choices(&self, id: &str) -> bool {
        let all = self.memory(id).map(of_item).unwrap_or_default();
        let taken = if self.goes.of == id { self.goes.taken.as_slice() } else { &[] };
        all.iter().all(|one| one.str("id").is_some_and(|one| taken.contains(&one)))
    }

    /// The agent takes what the message goes with that would go now: before
    /// its files are kept, and one after the other where that takes a moment.
    pub fn choose_for_next(&mut self, driver: &mut dyn Driver) {
        let Some(id) = self.next_up() else {
            // Others may choose meanwhile.
            self.goes.taken.clear();
            return;
        };
        if self.goes.of != id {
            (self.goes.of, self.goes.taken) = (id.clone(), Vec::new());
        }
        if self.goes.asked.is_some() || self.goes.again.is_some() || driver.blocked() {
            return;
        }
        let options = self.memory(&id).map(|item| of_item(item).to_vec()).unwrap_or_default();
        for (which, one) in CHOICES.iter().filter_map(|which| Some((*which, choice(&options, which)?))) {
            if self.goes.taken.contains(&which) {
                continue;
            }
            match self.choose_one(which, one, driver) {
                Ok(true) => self.goes.taken.push(which),
                Ok(false) => return,
                Err(why) => return self.not_had(&id, one, &why),
            }
        }
    }

    /// Has the agent take `one`, the choice of the option `which`: whether it
    /// has it, or takes a moment for it.
    fn choose_one(&mut self, which: &'static str, one: &J, driver: &mut dyn Driver) -> Result<bool, Refusal> {
        let value = one.str("value").unwrap_or_default();
        if !driver.takes_a_moment("option") {
            if choice(self.told.arr("options"), which).and_then(|o| o.str("value")) != Some(value) {
                driver.option(which, &J::from(value))?;
                self.chosen(which, &J::from(value));
            }
            return Ok(true);
        }
        self.goes.keys += 1;
        let key = format!("goes-with-{}", self.goes.keys);
        if driver.asks(&key, "option", &J::obj().with("do", "option").with("id", which).with("value", value))?.is_some() {
            return Ok(true);
        }
        self.goes.asked = Some(Asked { key, of: self.goes.of.clone(), id: which, until: Instant::now() + MOST });
        Ok(false)
    }

    /// What the agent answered with `key`: none where that was what the next
    /// message goes with, which nobody else waits for.
    pub(super) fn choice_came(&mut self, key: &str, result: Result<J, Refusal>) -> Option<Result<J, Refusal>> {
        let Some(asked) = self.goes.asked.take_if(|asked| asked.key == key) else { return Some(result) };
        match result {
            Ok(_) if asked.of == self.goes.of => self.goes.taken.push(asked.id),
            Ok(_) => {}
            Err(why) => self.not_taken(&asked, &why),
        }
        None
    }

    /// It is not to be had, `asked` for a message that may be gone by now.
    fn not_taken(&mut self, asked: &Asked, why: &Refusal) {
        let one = self.memory(&asked.of).filter(|item| item.str("state") == Some("waiting")).and_then(|item| choice(of_item(item), asked.id)).cloned();
        if let Some(one) = one {
            self.not_had(&asked.of, &one, why);
        }
    }

    /// `one` of what the message `id` goes with is not to be had: a moment
    /// later, where the agent works or asks something; else the message and
    /// those behind it wait for their person.
    fn not_had(&mut self, id: &str, one: &J, why: &Refusal) {
        if [open::works(), open::asks()].contains(why) {
            self.goes.again = Some(Instant::now() + AGAIN);
            return;
        }
        let words = format!("“{}” could not be chosen for the next message. {}", one.str("shown").or(one.str("value")).unwrap_or_default(), why.why);
        self.hold(&words);
        self.goes.held = Some((id.to_owned(), words));
    }

    pub(super) fn choosing(&mut self, now: Instant) {
        self.goes.again.take_if(|at| now >= *at);
        if let Some(asked) = self.goes.asked.take_if(|asked| now >= asked.until) {
            self.not_taken(&asked, &open::choose_there());
        }
    }

    /// The message `id` goes with something else from here on, or is gone:
    /// the queue is held for it no more.
    pub(super) fn chosen_anew(&mut self, id: &str) {
        if self.goes.of == id {
            self.goes.taken.clear();
        }
        if let Some((_, words)) = self.goes.held.take_if(|(held, _)| held == id)
            && self.held.as_ref() == Some(&words)
        {
            self.held = None;
        }
    }

    /// Whether `item` can go into the turn that runs: an agent in a Terminal
    /// is given nothing to choose while it works.
    pub(super) fn goes_into_a_turn(item: &J, driver: &dyn Driver) -> bool {
        of_item(item).is_empty() || !driver.takes_a_moment("option")
    }

    /// `item`, which its person sends now, goes once the agent has what it
    /// goes with: at once, or as the next of the queue where that takes a
    /// moment.
    pub(super) fn goes(&mut self, item: J, steer: bool, driver: &mut dyn Driver) -> Result<(), String> {
        match self.chosen_first(item, driver)? {
            Some(item) => self.dispatch(item, steer, driver),
            None => Ok(()),
        }
    }

    /// `item` once the agent has what it goes with: none where that takes a
    /// moment.
    fn chosen_first(&mut self, mut item: J, driver: &mut dyn Driver) -> Result<Option<J>, String> {
        let options = of_item(&item).to_vec();
        if options.is_empty() {
            return Ok(Some(item));
        }
        if driver.takes_a_moment("option") {
            if self.running.is_some() {
                return Err(format!("It goes with {}, which can only be chosen between two answers: it goes next.", named(&options)));
            }
            if self.goes.asked.as_ref().is_some_and(|asked| Some(asked.of.as_str()) != item.str("id")) {
                return Err(A_MOMENT.into());
            }
            self.goes.again = None;
            self.goes_past(&mut item);
            self.keep(item.with("state", "waiting"))?;
            self.next(driver);
            return Ok(None);
        }
        for (which, one) in CHOICES.iter().filter_map(|which| Some((*which, choice(&options, which)?))) {
            self.choose_one(which, one, driver).map_err(|refusal| format!("“{}” could not be chosen. {}", one.str("shown").unwrap_or_default(), refusal.why))?;
        }
        Ok(Some(item))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{person, request, talk};
    use super::super::{Event, Message, PAUSED};
    use super::*;

    /// An agent that writes down what it is given, in its order: in a
    /// Terminal it takes a moment for each choice, and the test answers.
    #[derive(Default)]
    struct Agent {
        terminal: bool,
        given: Vec<String>,
        /// The keys of the choices it was asked for.
        asked: Vec<String>,
        /// It takes no such model.
        has_not: Option<&'static str>,
    }

    impl Agent {
        fn takes(&mut self, id: &str, value: &str) -> Result<(), String> {
            self.given.push(format!("{id} {value}"));
            if self.has_not == Some(value) { Err("Choose it in the Terminal.".into()) } else { Ok(()) }
        }

        fn took(&mut self) -> Vec<String> {
            std::mem::take(&mut self.given)
        }
    }

    impl Driver for Agent {
        fn takes_a_moment(&self, _what: &str) -> bool {
            self.terminal
        }
        fn asks(&mut self, key: &str, _what: &str, request: &J) -> Result<Option<J>, String> {
            self.asked.push(key.to_owned());
            self.takes(request.str("id").unwrap(), request.str("value").unwrap()).map(|()| None)
        }
        fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
            self.takes(id, value.as_str().unwrap())
        }
        fn events(&mut self) -> Vec<Event> {
            Vec::new()
        }
        fn send(&mut self, message: &Message) -> Result<bool, String> {
            self.given.push(format!("“{}”", message.text));
            Ok(!message.steer)
        }
        fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
            Ok(false)
        }
        fn stop(&mut self, _hard: bool) -> Result<(), String> {
            Ok(())
        }
        fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
            Ok(())
        }
        fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
            Ok(())
        }
    }

    const OPTIONS: &str = r#"[
        {"id":"model","value":"opus","shown":"Opus","choices":[{"id":"opus","name":"Opus","efforts":["low","high","max"]},{"id":"haiku","name":"Haiku","efforts":["low"]},{"id":"old","name":"Old"}]},
        {"id":"effort","value":"high","shown":"High","choices":[{"id":"low","name":"Low"},{"id":"high","name":"High"},{"id":"max","name":"Max"}]},
        {"id":"mode","value":"default","shown":"Ask Before Edits","choices":[{"id":"default","name":"Ask Before Edits"},{"id":"plan","name":"Plan First"},{"id":"full","name":"Full Access","why":"Only where Claude Code was started with it."}]}
    ]"#;

    /// A conversation that offers those, with an answer that runs and
    /// `words`, which wait for its end: their ids.
    fn at_work(name: &str, agent: &mut Agent, words: &[&str]) -> (super::super::tests::Tried, Vec<String>) {
        let mut talk = talk(name);
        talk.apply(Event::State(J::obj().with("can", J::Arr(vec![J::from("steer")])).with("options", J::parse(OPTIONS).unwrap())), agent);
        ask(&mut talk, agent, r#"{"do":"send","text":"work"}"#).unwrap();
        let ids = words.iter().map(|text| ask(&mut talk, agent, &format!(r#"{{"do":"send","text":"{text}","when":"after"}}"#)).unwrap().str("id").unwrap().to_owned()).collect();
        assert_eq!(agent.took(), ["“work”"]);
        (talk, ids)
    }

    /// What a client hears of `asked`, each time with a key of its own.
    fn ask(talk: &mut Talk, agent: &mut Agent, asked: &str) -> Result<J, String> {
        by(talk, agent, &person(), asked)
    }

    fn by(talk: &mut Talk, agent: &mut Agent, who: &Who, asked: &str) -> Result<J, String> {
        let asked = request(asked).with("key", format!("k{}", talk.keys.len()));
        let answer = J::parse(&talk.request(who, &asked, agent)).unwrap();
        answer.str("error").map_or(Ok(answer.clone()), |why| Err(why.to_owned()))
    }

    fn done(talk: &mut Talk, agent: &mut Agent) {
        talk.apply(Event::Ended("done"), agent);
    }

    /// The agent in the Terminal answers what it was asked last.
    fn says(talk: &mut Talk, agent: &mut Agent, said: Result<J, Refusal>) {
        let key = agent.asked.last().cloned().unwrap();
        talk.apply(Event::Answer(key, said), agent);
    }

    fn goes_with(talk: &Talk, id: &str) -> String {
        named(of_item(&talk.item(id).unwrap()))
    }

    fn held(talk: &Talk) -> Option<String> {
        talk.state().str("held").map(str::to_owned)
    }

    fn with(id: &str, options: &str) -> String {
        format!(r#"{{"do":"edit","id":"{id}","text":"look","options":[{options}]}}"#)
    }

    const HAIKU: &str = r#"{"id":"model","value":"haiku"}"#;
    const LOW: &str = r#"{"id":"effort","value":"low"}"#;
    const PLANS: &str = r#"{"id":"mode","value":"plan"}"#;

    #[test]
    fn a_message_that_waits_goes_with_what_was_chosen_for_it_and_that_holds_from_then_on() {
        let mut agent = Agent::default();
        let (mut talk, ids) = at_work("with-own", &mut agent, &["look", "and then"]);
        assert!(talk.state().arr("can").iter().any(|can| can.as_str() == Some("options")));
        // In whatever order they come: the model is first, as an effort is
        // one of its own.
        ask(&mut talk, &mut agent, &with(&ids[0], &format!("{PLANS},{LOW},{HAIKU}"))).unwrap();
        assert_eq!((goes_with(&talk, &ids[0]).as_str(), goes_with(&talk, &ids[1]).as_str()), ("Haiku · Low · Plan First", ""));
        // Nothing of it holds before the message goes.
        assert_eq!((agent.took(), talk.head.str("model")), (vec![], None));
        done(&mut talk, &mut agent);
        assert_eq!(agent.took(), ["model haiku", "effort low", "mode plan", "“look”"]);
        assert_eq!((goes_with(&talk, &ids[0]).as_str(), talk.head.str("model"), talk.head.str("mode")), ("", Some("haiku"), Some("plan")));
        done(&mut talk, &mut agent);
        assert_eq!(agent.took(), ["“and then”"]);
    }

    #[test]
    fn in_a_terminal_each_is_taken_before_the_next_and_what_is_sent_meanwhile_comes_after() {
        let mut agent = Agent { terminal: true, ..Agent::default() };
        let (mut talk, ids) = at_work("with-there", &mut agent, &["look"]);
        ask(&mut talk, &mut agent, &with(&ids[0], &format!("{HAIKU},{LOW}"))).unwrap();
        done(&mut talk, &mut agent);
        assert_eq!(agent.took(), ["model haiku"]);
        assert!(!talk.next_goes(&agent) && talk.wake().is_some());
        ask(&mut talk, &mut agent, r#"{"do":"send","text":"and then"}"#).unwrap();
        // Another's answer is none of it.
        talk.apply(Event::Answer("k9".into(), Ok(J::obj())), &mut agent);
        assert_eq!(agent.took(), Vec::<String>::new());
        says(&mut talk, &mut agent, Ok(J::obj()));
        assert_eq!(agent.took(), ["effort low"]);
        says(&mut talk, &mut agent, Ok(J::obj()));
        assert_eq!(agent.took(), ["“look”"]);
        done(&mut talk, &mut agent);
        assert_eq!(agent.took(), ["“and then”"]);
    }

    #[test]
    fn a_message_never_goes_with_another_than_was_chosen_for_it() {
        for terminal in [false, true] {
            let mut agent = Agent { terminal, has_not: Some("haiku"), ..Agent::default() };
            let (mut talk, ids) = at_work(if terminal { "with-not-there" } else { "with-not" }, &mut agent, &["look", "and then"]);
            ask(&mut talk, &mut agent, &with(&ids[0], &format!("{HAIKU},{LOW}"))).unwrap();
            done(&mut talk, &mut agent);
            let why = "“Haiku” could not be chosen for the next message. Choose it in the Terminal.";
            assert_eq!((agent.took(), held(&talk).as_deref()), (vec!["model haiku".to_owned()], Some(why)));
            // Resume tries it once more.
            ask(&mut talk, &mut agent, r#"{"do":"go"}"#).unwrap();
            assert_eq!((agent.took(), held(&talk).as_deref()), (vec!["model haiku".to_owned()], Some(why)));
            // Another choice, and it goes; so does the one behind it.
            ask(&mut talk, &mut agent, &with(&ids[0], "")).unwrap();
            talk.next(&mut agent);
            assert_eq!((agent.took(), held(&talk)), (vec!["“look”".to_owned()], None));
            done(&mut talk, &mut agent);
            assert_eq!(agent.took(), ["“and then”"]);
        }
    }

    #[test]
    fn a_message_taken_out_holds_up_no_other_and_another_reason_stays() {
        let mut agent = Agent { has_not: Some("haiku"), ..Agent::default() };
        let (mut talk, ids) = at_work("with-dropped", &mut agent, &["look", "and then"]);
        ask(&mut talk, &mut agent, &with(&ids[0], HAIKU)).unwrap();
        done(&mut talk, &mut agent);
        assert!(held(&talk).is_some());
        ask(&mut talk, &mut agent, &format!(r#"{{"do":"drop","id":"{}"}}"#, ids[0])).unwrap();
        talk.next(&mut agent);
        assert_eq!((agent.took(), held(&talk)), (vec!["model haiku".to_owned(), "“and then”".to_owned()], None));
        // Its person stopped it meanwhile: what waits, waits for that.
        let (mut talk, ids) = at_work("with-paused", &mut agent, &["look"]);
        ask(&mut talk, &mut agent, &with(&ids[0], HAIKU)).unwrap();
        done(&mut talk, &mut agent);
        talk.hold(PAUSED);
        ask(&mut talk, &mut agent, &with(&ids[0], "")).unwrap();
        assert_eq!(held(&talk).as_deref(), Some(PAUSED));
    }

    #[test]
    fn it_is_asked_again_a_moment_later_where_the_agent_works_or_asks_something() {
        let mut agent = Agent { terminal: true, ..Agent::default() };
        let (mut talk, ids) = at_work("with-later", &mut agent, &["look"]);
        ask(&mut talk, &mut agent, &with(&ids[0], HAIKU)).unwrap();
        done(&mut talk, &mut agent);
        let now = Instant::now();
        for why in [open::works(), open::asks()] {
            says(&mut talk, &mut agent, Err(why));
            assert_eq!((agent.took(), held(&talk)), (vec!["model haiku".to_owned()], None));
            talk.tick(now);
            talk.next(&mut agent);
            assert_eq!(agent.took(), Vec::<String>::new(), "not in the same moment");
            talk.tick(Instant::now() + AGAIN);
            talk.next(&mut agent);
        }
        says(&mut talk, &mut agent, Ok(J::obj()));
        assert_eq!(agent.took(), ["model haiku", "“look”"]);
    }

    #[test]
    fn one_that_never_answers_holds_the_queue_after_a_while() {
        let mut agent = Agent { terminal: true, ..Agent::default() };
        let (mut talk, ids) = at_work("with-silent", &mut agent, &["look"]);
        ask(&mut talk, &mut agent, &with(&ids[0], HAIKU)).unwrap();
        done(&mut talk, &mut agent);
        talk.tick(Instant::now() + MOST);
        assert_eq!(held(&talk).as_deref(), Some("“Haiku” could not be chosen for the next message. Choose it in the Terminal."));
        // What it says after that changes nothing.
        says(&mut talk, &mut agent, Ok(J::obj()));
        assert_eq!(agent.took(), ["model haiku"]);
    }

    /// The conversation may have gone on with another model meanwhile: each
    /// is asked for anew.
    #[test]
    fn what_the_agent_had_taken_is_asked_for_again_where_an_answer_came_between() {
        let mut agent = Agent { terminal: true, ..Agent::default() };
        let (mut talk, ids) = at_work("with-between", &mut agent, &["look"]);
        ask(&mut talk, &mut agent, &with(&ids[0], &format!("{HAIKU},{LOW}"))).unwrap();
        done(&mut talk, &mut agent);
        says(&mut talk, &mut agent, Ok(J::obj()));
        assert_eq!(agent.took(), ["model haiku", "effort low"]);
        // Its person wrote in the Terminal.
        talk.apply(Event::Set(request(r#"{"id":"t-1","kind":"turn","began":1}"#)), &mut agent);
        says(&mut talk, &mut agent, Err(open::works()));
        talk.tick(Instant::now() + AGAIN);
        done(&mut talk, &mut agent);
        assert_eq!(agent.took(), ["model haiku"]);
    }

    #[test]
    fn only_what_the_agent_offers_is_chosen_and_only_by_its_person() {
        let mut agent = Agent::default();
        let (mut talk, ids) = at_work("with-offered", &mut agent, &["look"]);
        for (options, why) in [
            (r#"{"id":"model","value":"gone"}"#, "That is not one of the choices."),
            (r#"{"id":"mode","value":"full"}"#, "Only where Claude Code was started with it."),
            (r#"{"id":"thinking","value":"off"}"#, "This agent has no such option."),
            // One of the other model's levels, and one of a model that has
            // none.
            (r#"{"id":"model","value":"haiku"},{"id":"effort","value":"max"}"#, "That is not one of the choices."),
            (r#"{"id":"model","value":"old"},{"id":"effort","value":"low"}"#, "That is not one of the choices."),
        ] {
            assert_eq!(ask(&mut talk, &mut agent, &with(&ids[0], options)).unwrap_err(), why);
            assert_eq!(goes_with(&talk, &ids[0]), "");
        }
        let inside = Who { inside: true, by: "Terminal 4".into() };
        assert_eq!(by(&mut talk, &mut agent, &inside, r#"{"do":"send","text":"do all","options":[{"id":"mode","value":"plan"}]}"#).unwrap_err(), BY_A_PERSON);
        let task = r#"{"do":"send","text":"do all","task":{"id":"0123456789abcdef","name":"Nightly"},"options":[{"id":"mode","value":"plan"}]}"#;
        assert_eq!(ask(&mut talk, &mut agent, task).unwrap_err(), BY_A_PERSON);
        assert_eq!((agent.took(), talk.queue().len()), (vec![], 1));
    }

    #[test]
    fn one_sent_with_a_choice_goes_once_the_agent_has_it() {
        let send = format!(r#"{{"do":"send","text":"look","options":[{HAIKU}]}}"#);
        // By itself, and into an answer that runs.
        let mut agent = Agent::default();
        let (mut talk, _) = at_work("with-sent", &mut agent, &[]);
        ask(&mut talk, &mut agent, &send).unwrap();
        assert_eq!(agent.took(), ["model haiku", "“look”"]);
        // Where it is not to be had, nothing is sent, and the words are the
        // person's.
        agent.has_not = Some("haiku");
        talk.told.set("options", J::parse(OPTIONS).unwrap());
        assert_eq!(ask(&mut talk, &mut agent, &send).unwrap_err(), "“Haiku” could not be chosen. Choose it in the Terminal.");
        assert_eq!((agent.took(), talk.queue().len()), (vec!["model haiku".to_owned()], 0));
        // In a Terminal nothing is chosen while it works: it goes next.
        let mut agent = Agent { terminal: true, ..Agent::default() };
        let (mut talk, _) = at_work("with-sent-there", &mut agent, &[]);
        ask(&mut talk, &mut agent, &send).unwrap();
        assert_eq!((agent.took(), talk.queue().len()), (vec![], 1));
        done(&mut talk, &mut agent);
        says(&mut talk, &mut agent, Ok(J::obj()));
        assert_eq!(agent.took(), ["model haiku", "“look”"]);
        done(&mut talk, &mut agent);
        ask(&mut talk, &mut agent, &send).unwrap();
        assert_eq!(agent.took(), ["model haiku"]);
        says(&mut talk, &mut agent, Ok(J::obj()));
        assert_eq!(agent.took(), ["“look”"]);
    }

    #[test]
    fn send_now_takes_its_choice_first_and_says_so_where_none_is_taken_now() {
        let now = |id: &str| format!(r#"{{"do":"now","id":"{id}"}}"#);
        let mut agent = Agent { terminal: true, ..Agent::default() };
        let (mut talk, ids) = at_work("with-now-there", &mut agent, &["look", "and then", "at last"]);
        ask(&mut talk, &mut agent, &with(&ids[1], &format!("{HAIKU},{LOW}"))).unwrap();
        assert_eq!(ask(&mut talk, &mut agent, &now(&ids[1])).unwrap_err(), "It goes with Haiku · Low, which can only be chosen between two answers: it goes next.");
        assert_eq!((agent.took(), talk.queue().len()), (vec![], 3));
        // Past the others, which its person held.
        talk.hold(PAUSED);
        done(&mut talk, &mut agent);
        assert_eq!(agent.took(), Vec::<String>::new());
        ask(&mut talk, &mut agent, &now(&ids[1])).unwrap();
        assert_eq!(ask(&mut talk, &mut agent, &now(&ids[1])).map(|_| agent.took()), Ok(vec!["model haiku".to_owned()]), "asked twice");
        says(&mut talk, &mut agent, Ok(J::obj()));
        says(&mut talk, &mut agent, Ok(J::obj()));
        assert_eq!((agent.took(), held(&talk).as_deref()), (vec!["effort low".to_owned(), "“look”".to_owned()], Some(PAUSED)));
        assert_eq!(talk.queue(), [ids[0].as_str(), ids[2].as_str()]);
        // Into the answer that runs, where the agent takes one meanwhile.
        let mut agent = Agent::default();
        let (mut talk, ids) = at_work("with-now", &mut agent, &["look"]);
        ask(&mut talk, &mut agent, &with(&ids[0], HAIKU)).unwrap();
        ask(&mut talk, &mut agent, &now(&ids[0])).unwrap();
        assert_eq!(agent.took(), ["model haiku", "“look”"]);
    }

    #[test]
    fn those_that_go_with_something_else_are_not_made_one_message() {
        let mut agent = Agent::default();
        let (mut talk, ids) = at_work("with-one", &mut agent, &["one", "two", "three"]);
        ask(&mut talk, &mut agent, &format!(r#"{{"do":"edit","id":"{}","text":"three","options":[{HAIKU}]}}"#, ids[2])).unwrap();
        talk.as_one();
        let words = |talk: &Talk| talk.queue().iter().map(|id| talk.item(id).unwrap().str("text").unwrap().to_owned()).collect::<Vec<_>>();
        assert_eq!(words(&talk), ["one\n\ntwo", "three"]);
        // Those behind it go with what it goes with.
        ask(&mut talk, &mut agent, &format!(r#"{{"do":"move","id":"{}","place":0}}"#, ids[2])).unwrap();
        talk.as_one();
        assert_eq!((words(&talk), goes_with(&talk, &ids[2])), (vec!["three\n\none\n\ntwo".to_owned()], "Haiku".to_owned()));
    }

    #[test]
    fn one_that_was_not_sent_goes_again_with_what_it_was_to_go_with() {
        let mut agent = Agent::default();
        let (mut talk, ids) = at_work("with-again", &mut agent, &["look", "and then"]);
        for id in &ids {
            ask(&mut talk, &mut agent, &format!(r#"{{"do":"edit","id":"{id}","text":"look","options":[{HAIKU}]}}"#)).unwrap();
        }
        talk.hold(PAUSED);
        done(&mut talk, &mut agent);
        for id in &ids {
            talk.user_state(id, "failed", Some("Not sent."));
        }
        talk.held = None;
        ask(&mut talk, &mut agent, &format!(r#"{{"do":"send","text":"look","instead":"{}"}}"#, ids[0])).unwrap();
        assert_eq!(agent.took(), ["model haiku", "“look”"]);
        // Changed, it goes with what its person has in front of them.
        done(&mut talk, &mut agent);
        ask(&mut talk, &mut agent, &format!(r#"{{"do":"send","text":"look here","instead":"{}"}}"#, ids[1])).unwrap();
        assert_eq!(agent.took(), ["“look here”"]);
    }
}
