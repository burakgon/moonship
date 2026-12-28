//! What the Helpers ask that this conversation's agent began, in its chat
//! (0.51): one line over the field, "Codex asks: Which colour?", with Show.
//! That brings the card it is answered on, as a question of the agent's own,
//! and Esc makes it a line again. The conversation goes on meanwhile: what its
//! own agent asks comes first, and what was written in the field stands there
//! still once the card is away.

use super::composer::Press;
use super::model::Item;
use super::question::begins;
use super::text;
use super::view::{Talk, Want};
use crate::app::{
    card::Paint,
    icons::Icon,
    page::{self, Lit, Notice, Part, Tone},
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::{helper_asks, js::J};

/// The longest name that a button says.
const NAME: usize = 20;

fn name(helper: &J) -> String {
    text::as_is(helper.str("name").filter(|name| !name.is_empty()).unwrap_or("A Helper"))
}

/// The cards of what is asked now, by what the state tells of every Helper:
/// the first begun first.
pub(super) fn cards(state: &J) -> Vec<Item> {
    let card = |helper: &J| {
        let card = helper_asks(&name(helper), helper.str("says")?).with("id", helper.str("ask")?);
        Item::of(card.with("skip", "stop").with("from", helper.clone()).with("state", "open"), 0)
    };
    state.arr("helpers").iter().filter_map(card).collect()
}

/// The Helper that asks what the card `ask` does, where it is one's.
pub(super) fn of(ask: &Item) -> Option<&J> {
    ask.j.get("from").filter(|_| ask.kind == "ask")
}

/// What the line under a Helper's question says of it, which leads to its
/// conversation.
pub(super) fn works_on(helper: &J) -> String {
    match helper.str("about").filter(|about| !about.is_empty()) {
        Some(about) => format!("Works on: {about}"),
        None => "Its conversation".to_owned(),
    }
}

/// What the button says that ends what a Helper does, or the agent.
pub(super) fn stop(ask: &Item) -> String {
    let named = of(ask).map(name).filter(|name| name.chars().count() <= NAME);
    named.map_or_else(|| "Stop".to_owned(), |name| format!("Stop {name}"))
}

/// What the empty field says while it takes the answer.
pub(super) fn hint(ask: &Item) -> Option<String> {
    let named = name(of(ask)?);
    Some(if named.chars().count() <= NAME { format!("Answer {named} in your own words") } else { "Answer it in your own words".to_owned() })
}

impl Talk {
    /// Whether the card over the field is a Helper's: the field is its
    /// answer's then.
    pub(super) fn answers_helper(&self) -> bool {
        self.open_ask().is_some_and(|ask| of(ask).is_some())
    }

    /// Whether a line over the field says that one asks: not while their
    /// cards stand there.
    pub(super) fn has_helper_line(&self) -> bool {
        !self.opened.helpers && !self.conv.helper_asks.is_empty()
    }

    /// What it says: the first one's question, and how many more ask.
    fn helper_line(&self) -> Option<String> {
        let all = self.conv.helper_asks.as_slice();
        let helper = of(all.first()?)?;
        let who = match all.len() {
            1 => format!("{} asks", name(helper)),
            n => format!("{} and {} more ask", name(helper), n - 1),
        };
        Some(format!("{who}: {}", begins(helper.str("says").unwrap_or_default())))
    }

    /// Draws it in `r`, cut where it has no room; what it says.
    pub(super) fn paint_helper_line(&mut self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect) -> String {
        let (Some(words), Some(ask)) = (self.helper_line(), self.conv.helper_asks.first()) else { return String::new() };
        let press = Press::Helper(ask.id.clone());
        let notice = Notice { tone: Tone::Plain, icon: Some(Icon::Question), words: &words, buttons: &["Show"], boxed: true };
        let laid = page::notice_at(r, &notice, p.scale);
        let lit = Lit::hover((self.dock_hover.as_ref() == Some(&press)).then_some(Part::NoticeButton(0)));
        page::notice(p, &laid, &notice, lit, t, &mut page::quiet);
        self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (press, b)));
        words
    }

    /// Brings the card `ask` of a Helper's over the field, which takes the
    /// answer from here on.
    pub(super) fn show_helper(&mut self, ask: String) {
        self.opened.helpers = true;
        self.composer.shut_menu();
        self.bring_forward(ask);
        self.follow_ask();
        // Whoever pressed Show has seen what it asks.
        if self.answers_helper() {
            if let Some(asking) = &mut self.asking {
                asking.guarded = false;
            }
            self.write_own();
        }
    }

    /// Makes a line of the card in front again, where that is a Helper's:
    /// what was written for it stays with it. Whether it was one.
    pub(super) fn put_helper_away(&mut self) -> bool {
        if !self.answers_helper() {
            return false;
        }
        (self.opened.helpers, self.lingering) = (false, None);
        self.card_hits.clear();
        if let Some(over) = self.asking.take() {
            if self.is_live(&over.ask) && !over.told {
                self.put_card_aside(over);
            } else {
                // Asked no more: its words are the field's.
                let _ = self.carry_or_leave(over, None);
            }
        }
        self.follow_ask();
        true
    }

    /// Goes to the conversation of the Helper whose card is in front.
    pub(super) fn go_to_helper(&mut self) -> bool {
        let terminal = self.open_ask().and_then(of).and_then(|helper| helper.str("terminal")?.parse().ok());
        self.wants.extend(terminal.map(Want::Visit));
        terminal.is_some()
    }

    /// Whether a Helper asks the question that `print` tells from others.
    pub(super) fn helper_asks(&self, print: &str) -> bool {
        self.conv.helper_asks.iter().any(|ask| super::answers::print(&ask.j).as_deref() == Some(print))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::Pick;
    use super::super::asking::tests::heard::{chat, hears};
    use super::*;
    use crate::app::renderer::Mark;
    use crate::app::theme::DARK;
    use desktop::window::Key;
    use std::time::Instant;

    const RETURN: u16 = 0x24;
    const ESCAPE: u16 = 0x35;

    /// The state with the Helpers begun here, each by its receipt with its
    /// name and what it asks, if anything; and with what the agent asks.
    fn state(asks: &str, helpers: &[(&str, &str, &str)]) -> String {
        let one = |(id, name, says): &(&str, &str, &str)| {
            let at = if says.is_empty() { r#""at":"works""#.to_owned() } else { format!(r#""at":"asks","says":"{says}","ask":"{id}""#) };
            format!(r#"{{"id":"{id}","session":"{id}","terminal":"{}","agent":"codex","name":"{name}","about":"Check the page",{at}}}"#, &id[1..])
        };
        format!(r#""state":{{"phase":"working","can":["stop","steer"],{asks}"helpers":[{}]}}"#, helpers.iter().map(one).collect::<Vec<_>>().join(","))
    }

    fn told(helpers: &[(&str, &str, &str)]) -> String {
        format!("{{{}}}", state("", helpers))
    }

    /// Draws what stands over the field: the line of the Helpers, if there is
    /// one, and all the words that are drawn.
    fn drawn(talk: &mut Talk) -> (Option<String>, Vec<String>) {
        let mut marks = Vec::new();
        let column = Rect { x: 0, y: 0, width: 700, height: 600 };
        talk.dock_hits.clear();
        talk.paint_notices(&mut Paint { marks: &mut marks, scale: 1. }, &DARK, column, 600);
        talk.paint_cards(&mut Paint { marks: &mut marks, scale: 1. }, &DARK, column, 500);
        // As the dock keeps it: a card is new from when it was first drawn.
        if let Some(asking) = &mut talk.asking {
            (asking.drawn, asking.came) = (true, None);
        }
        let line = talk.notices_said.iter().find(|(of, ..)| *of == "helper").map(|(_, _, words)| words.clone());
        let words = marks.iter().filter_map(|mark| if let Mark::Label { text, .. } = mark { Some(text.to_string()) } else { None }).collect();
        (line, words)
    }

    fn line(talk: &mut Talk) -> Option<String> {
        drawn(talk).0
    }

    fn show(talk: &mut Talk, ask: &str) -> Vec<String> {
        assert!(talk.dock_hits.iter().any(|(press, _)| *press == Press::Helper(ask.into())));
        talk.dock_press(Press::Helper(ask.into()));
        let (line, words) = drawn(talk);
        assert_eq!(line, None);
        words
    }

    fn key(talk: &mut Talk, code: u16) -> bool {
        talk.card_key(&Key { code, ..Key::default() }, 1.)
    }

    /// The card in front, what was written for it, and what the field holds
    /// for the conversation.
    fn stands(talk: &Talk) -> (Option<&str>, &str, &str) {
        let asking = talk.asking.as_ref();
        (asking.map(|a| a.ask.as_str()), asking.and_then(|a| a.own.first()).map_or("", |own| own.words.field.value.as_str()), talk.composer.text())
    }

    /// The conversation goes on beside it: what is written goes as ever, and
    /// Esc is not the question's, until its card was asked for.
    #[test]
    fn a_line_says_what_a_helper_asks_and_its_card_takes_the_answer() {
        let mut talk = chat();
        hears(&mut talk, &[told(&[("r5", "Codex", ""), ("r6", "Survey", r"Which **colour**?\n\n- Blue\n- Red")])]);
        let (says, words) = drawn(&mut talk);
        assert_eq!(says.as_deref(), Some("Survey asks: Which colour?"));
        assert!(words.contains(&"Show".to_owned()) && talk.open_ask().is_none() && !key(&mut talk, ESCAPE), "{words:?}");
        talk.composer.set("And the docs");
        assert!(talk.send(false));
        assert_eq!(talk.asked.last().unwrap().1.str("when"), Some("now"));

        let card = show(&mut talk, "r6").concat();
        for wanted in ["Survey asks: Which colour?", "Blue", "Works on: Check the page", "Stop Survey", "Answer"] {
            assert!(card.contains(wanted), "{wanted}: {card}");
        }
        assert_eq!(talk.own_hint(), "Answer Survey in your own words");
        // An empty answer is none.
        assert!(key(&mut talk, RETURN) && talk.asked.last().unwrap().1.str("do") == Some("send"));
        talk.insert("Blue");
        assert_eq!(stands(&talk), (Some("r6"), "Blue", ""));
        assert!(key(&mut talk, RETURN));
        let (key, request) = talk.asked.last().unwrap().clone();
        assert_eq!((request.str("do"), request.str("ask"), request.get("answers").unwrap().text().as_str()), (Some("answer"), Some("r6"), r#"{"q1":["Blue"]}"#));
        hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true}}"#), told(&[("r5", "Codex", ""), ("r6", "Survey", "")])]);
        talk.follow_ask();
        assert!(line(&mut talk).is_none() && talk.asking.is_none() && !talk.opened.helpers && talk.composer.empty());
        // What is asked next begins as a line again.
        hears(&mut talk, &[told(&[("r5", "Codex", "Which file?"), ("r6", "Survey", "")])]);
        talk.follow_ask();
        assert_eq!((line(&mut talk).as_deref(), talk.asking.is_none()), (Some("Codex asks: Which file?"), true));
    }

    /// Words for the conversation stand in the field as the card is asked
    /// for: they are out of sight while it is answered, and none of the two
    /// ever goes as the other.
    #[test]
    fn what_was_written_in_the_field_is_there_again_after_the_card() {
        let mut talk = chat();
        hears(&mut talk, &[told(&[("r6", "Survey", "Which colour?")])]);
        talk.composer.set("And then the docs");
        line(&mut talk);
        show(&mut talk, "r6");
        assert!(talk.own_field().is_some());
        assert!(key(&mut talk, RETURN) && talk.asked.is_empty());
        talk.insert("Blu");
        assert_eq!(stands(&talk), (Some("r6"), "Blu", "And then the docs"));
        // Esc makes it a line again, at once; the next one is the agent's.
        assert!(key(&mut talk, ESCAPE));
        assert_eq!((line(&mut talk).as_deref(), stands(&talk), talk.own_field().is_none()), (Some("Survey asks: Which colour?"), (None, "", "And then the docs"), true));
        assert!(!key(&mut talk, ESCAPE));
        // It is found as it was left.
        show(&mut talk, "r6");
        talk.insert("e");
        assert_eq!(stands(&talk), (Some("r6"), "Blue", "And then the docs"));
        assert!(key(&mut talk, RETURN));
        assert_eq!(talk.asked.last().unwrap().1.get("answers").unwrap().text(), r#"{"q1":["Blue"]}"#);
        // Not taken, all of it is there, with why.
        let (request, _) = talk.asked.last().unwrap().clone();
        hears(&mut talk, &[format!(r#"{{"re":"{request}","error":"Moonship did not answer. Try again."}}"#)]);
        assert_eq!((stands(&talk), talk.asking.as_ref().unwrap().said.as_deref()), ((Some("r6"), "Blue", "And then the docs"), Some("Moonship did not answer. Try again.")));
        // Asked no more, what was written for it stands after the message,
        // and the field says so.
        hears(&mut talk, &[told(&[("r6", "Survey", "")])]);
        talk.follow_ask();
        talk.lingering.as_mut().unwrap().1 = Instant::now();
        talk.follow_ask();
        assert_eq!((stands(&talk), talk.composer.warning.is_some()), ((None, "", "And then the docs\n\nBlue"), true));
    }

    /// Several are one line, and one goes through their cards; what the agent
    /// asks itself comes before them, and takes no card from under the
    /// fingers.
    #[test]
    fn several_are_one_line_and_the_agents_own_questions_come_first() {
        let both = [("r5", "Codex", "Which file?"), ("r6", "Survey", "Which colour?")];
        let mut talk = chat();
        hears(&mut talk, &[told(&both)]);
        assert_eq!(line(&mut talk).as_deref(), Some("Codex and 1 more ask: Which file?"));
        show(&mut talk, "r5");
        assert_eq!(talk.nth("r5"), Some((1, 2)));
        talk.card_press(&Pick::Card(true));
        assert_eq!((stands(&talk).0, talk.nth("r6")), (Some("r6"), Some((2, 2))));
        drawn(&mut talk);
        talk.insert("Bl");
        let own = r#"{"id":"a","kind":"ask","at":5,"state":"open","of":"allow","title":"Run this command?","code":"npm test","choices":[{"id":"yes","name":"Allow","main":true},{"id":"no","name":"Don’t Allow","no":true}]}"#;
        hears(&mut talk, &[format!(r#"{{"set":[{own}],{}}}"#, state(r#""asks":["a"],"#, &both))]);
        talk.follow_ask();
        assert_eq!((stands(&talk), talk.nth("r6")), ((Some("r6"), "Bl", ""), Some((3, 3))));
        // Out of the way of it, the agent's own is there.
        drawn(&mut talk);
        assert!(key(&mut talk, ESCAPE));
        assert!(line(&mut talk).is_some());
        assert_eq!((stands(&talk).0, talk.nth("a")), (Some("a"), None));
        show(&mut talk, "r5");
        assert_eq!((stands(&talk).0, talk.nth("r5")), (Some("r5"), Some((2, 3))));
    }

    /// The button that ends it names whom it ends, and what was written is in
    /// the field then; the line under what is asked leads to the Helper.
    #[test]
    fn a_helper_is_stopped_by_its_name_and_its_own_conversation_is_a_press_away() {
        let mut talk = chat();
        hears(&mut talk, &[told(&[("r6", "Survey", "Which colour?")])]);
        line(&mut talk);
        show(&mut talk, "r6");
        talk.card_press(&Pick::Whose);
        assert!(matches!(talk.wants.pop(), Some(Want::Visit(6))));
        talk.insert("Not sure");
        talk.card_press(&Pick::Skip);
        assert_eq!(talk.asked.last().unwrap().1.get("answers").unwrap().text(), "{}");
        assert_eq!(talk.composer.text(), "Not sure");
        let long = Item::of(J::parse(r#"{"id":"r1","kind":"ask","from":{"name":"Whoever looks through the pages"}}"#).unwrap(), 0).unwrap();
        assert_eq!((stop(&long).as_str(), hint(&long).as_deref()), ("Stop", Some("Answer it in your own words")));
        assert_eq!(works_on(&J::obj()), "Its conversation");
    }
}
