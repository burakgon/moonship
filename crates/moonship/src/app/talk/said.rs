//! What is asked for in a chat while one talks into it waits for the last of
//! what is said, as Save and Comment do in the other fields: talking ends, and
//! it is done once the words stand. And what is said belongs to what stood in
//! front of its person as they began: to a card it is an answer in one's own
//! words, or why not. That card's buttons wait for it; and once that card has
//! gone the words stand in the field, unsent, and answer no other.

use super::{
    asking::Pick,
    composer::Press,
    view::{TERMINAL, Talk, Want},
};

/// What was pressed, or its key.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Asked {
    Card(Pick),
    /// To the question after the one in front, or to the one before it.
    Turn(bool),
    Send,
    /// Sent the other way, where there are two.
    Other,
    /// Sent, and on to the next agent that waits.
    Onward,
}

/// What is known of what is being said.
#[derive(Debug, Default)]
pub(super) struct Said {
    /// It was for a card as it began.
    card: bool,
    /// What waits for its end, and whether that is for the card.
    waits: Option<(Asked, bool)>,
}

impl Talk {
    /// What is said from now on is for what the field shows now: the answer
    /// to the question in front in one's own words, why not, or a message. A
    /// recording heard again was begun before what stands there, and so was
    /// what is said under a card that has only just come: a message.
    pub(super) fn begins_saying(&mut self, again: bool) {
        self.follow_ask();
        self.note_hears(!again);
        let late = again || self.held_back() || self.on_its_way() || self.under_the_press();
        let card = !late && (self.own_field().is_some() || self.reason_may_be_said());
        self.saying = true;
        if let Some(a) = &mut self.asking {
            a.hears = card.then_some(a.question);
            a.before |= late;
            // As words written there do.
            if card {
                a.due = None;
            }
        }
        self.said = Said { card, waits: None };
    }

    /// Whether the card in front is an approval whose no, or whose notes,
    /// what is said goes with.
    fn reason_may_be_said(&self) -> bool {
        let approval = self.open_ask().is_some_and(|ask| ask.str("of") == "allow" && !super::asking::takes_no_words(ask));
        approval && (self.note_is_heard() || self.refusable() && !self.a_message())
    }

    /// Nothing is said into it any more: what was heard has landed, or went.
    pub(super) fn ends_saying(&mut self) {
        self.saying = false;
        self.said = Said::default();
        self.note_hears(false);
        if let Some(a) = &mut self.asking {
            a.hears = None;
        }
        self.written_anew();
    }

    /// Whether what is being said is for the card in front, and for the
    /// question that it shows.
    pub(super) fn says_to_card(&self) -> bool {
        self.saying && self.asking.as_ref().is_some_and(|a| !a.told && a.hears == Some(a.question))
    }

    /// Whether what was being said was for a card that is not in front any
    /// more: then it sends nothing.
    pub(super) fn said_to_one_gone(&self) -> bool {
        self.said.card && !self.says_to_card()
    }

    /// Whether what is asked for waits for the end of what is being said. It
    /// is not done now then: talking ends for it. A yes leaves the words in
    /// the field, and a choice is taken in their place: neither waits.
    pub(super) fn words_first(&mut self, asked: Asked) -> bool {
        let (card, note) = (self.says_to_card(), self.note_is_heard());
        let waits = match &asked {
            Asked::Send | Asked::Other | Asked::Onward => self.saying && !note,
            Asked::Card(Pick::Choice(id)) => card && id != TERMINAL && (note || self.says_no(id)),
            Asked::Card(Pick::Answer | Pick::Back | Pick::Fold) | Asked::Turn(_) => card,
            Asked::Card(_) => false,
        };
        if waits {
            self.said.waits = Some((asked, card));
            self.wants.push(Want::EndsSaying);
        }
        waits
    }

    /// What was said comes to its place, and what waited for it is done; or it
    /// is sent, where Return was pressed (`sends`). Whether there was room for
    /// it: with nothing said there is nothing to wait for.
    pub(super) fn lands(&mut self, words: &str, sends: bool) -> bool {
        let taken = words.is_empty() || self.takes_said(words);
        if !taken {
            self.said.waits = None;
        } else if !self.does_what_waited() && sends {
            self.sends_what_was_said();
        }
        taken
    }

    /// Does what waited for the words, but not on a card that has gone.
    /// Whether anything did.
    fn does_what_waited(&mut self) -> bool {
        let Some((asked, on_card)) = self.said.waits.take() else { return false };
        self.follow_ask();
        let gone = on_card && !self.says_to_card();
        self.ends_saying();
        match asked {
            _ if gone => {}
            Asked::Card(pick) => self.card_press(&pick),
            Asked::Turn(later) => self.turn_question(later),
            Asked::Send => self.dock_press(Press::Send),
            Asked::Other => self.dock_press(Press::Other),
            Asked::Onward => self.send_onward(),
        }
        true
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears, question, tells};
    use super::super::sending::pressed;
    use super::*;
    use crate::chat::js::J;
    use desktop::window::modifiers;

    const RUN: &str = r#""of":"allow","title":"Run rm -r build?","choices":[{"id":"yes","name":"Allow","main":true},{"id":"no","name":"Don’t Allow","no":true}]"#;

    /// `card` comes, is drawn, and has been there for a while.
    fn comes(talk: &mut Talk, id: &str, card: &str) {
        hears(talk, &tells(id, card, "open"));
        talk.follow_ask();
        let asking = talk.asking.as_mut().unwrap();
        (asking.drawn, asking.seen_end, asking.guarded, asking.next, asking.since) = (true, true, false, false, None);
    }

    fn no() -> Pick {
        Pick::Choice("no".into())
    }

    /// What was asked of the agent: what to do, and with which words.
    fn asked(talk: &Talk) -> Vec<String> {
        let words = |request: &J| match request.str("do") {
            Some("answer") => format!("{} {} {}", request.str("ask").unwrap(), request.str("choice").unwrap_or_default(), request.str("words").map(str::to_owned).or(request.get("answers").map(J::text)).unwrap_or_default()),
            _ => format!("{} {} {}", request.str("do").unwrap(), request.str("when").unwrap_or_default(), request.str("text").unwrap_or_default()),
        };
        talk.asked.iter().map(|(_, request)| words(request)).filter(|words| !words.starts_with("draft")).collect()
    }

    fn waits(talk: &mut Talk) -> bool {
        let wants = std::mem::take(&mut talk.wants);
        wants.iter().any(|want| matches!(want, Want::EndsSaying))
    }

    #[test]
    fn dont_allow_waits_for_the_reason_one_says_and_a_yes_does_not() {
        let mut talk = chat();
        comes(&mut talk, "a1", RUN);
        talk.begins_saying(false);
        assert!(talk.says_to_card());
        talk.card_press(&no());
        assert_eq!((asked(&talk), waits(&mut talk)), (vec![], true), "the last words are on their way");
        assert!(talk.lands("move it away instead", false));
        assert_eq!((asked(&talk), talk.composer.empty()), (vec!["a1 no move it away instead".to_owned()], true));

        let mut talk = chat();
        comes(&mut talk, "a1", RUN);
        talk.begins_saying(false);
        talk.card_press(&Pick::Choice("yes".into()));
        assert_eq!((asked(&talk), waits(&mut talk)), (vec!["a1 yes ".to_owned()], false));
        // With nothing said there is nothing to wait for.
        let mut talk = chat();
        comes(&mut talk, "a1", RUN);
        talk.begins_saying(false);
        talk.card_press(&no());
        assert!(waits(&mut talk) && talk.lands("", false));
        assert_eq!(asked(&talk), ["a1 no "]);
    }

    /// The key that sends and leads on gives no yes for good while one says
    /// why not, and waits for the last words, over a card as without one.
    #[test]
    fn the_key_that_sends_and_leads_on_waits_for_what_one_says_and_allows_nothing() {
        let command = if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND };
        let key = pressed(0x24, command | modifiers::OPTION);
        let onward = |talk: &mut Talk| std::mem::take(&mut talk.wants).iter().any(|want| matches!(want, Want::Onward));
        let always = RUN.replace(r#"{"id":"no""#, r#"{"id":"always","name":"Always Allow"},{"id":"no""#);
        for typed in ["", "Not now, "] {
            let mut talk = chat();
            comes(&mut talk, "a1", &always);
            talk.composer.set(typed);
            talk.begins_saying(false);
            assert!(talk.card_key(&key, 1.));
            assert_eq!((asked(&talk), waits(&mut talk)), (vec![], true), "{typed:?}");
            assert!(talk.lands("use the other folder", false));
            assert_eq!((asked(&talk), onward(&mut talk)), (vec![format!("a1 no {typed}use the other folder")], true));
        }
        let mut talk = chat();
        talk.begins_saying(false);
        talk.send_onward();
        assert_eq!((asked(&talk), waits(&mut talk)), (vec![], true));
        assert!(talk.lands("also add tests for it", false));
        assert_eq!((asked(&talk), onward(&mut talk)), (vec!["send now also add tests for it".to_owned()], true));
        // With nothing said and nothing written it is the standing answer.
        let mut talk = chat();
        comes(&mut talk, "a1", &always);
        assert!(talk.card_key(&key, 1.));
        assert_eq!(asked(&talk), ["a1 always "]);
    }

    /// Where one has gone to another chat before the last words are there,
    /// they are sent all the same, and it leads nobody on: neither then nor
    /// once one is back.
    #[test]
    fn the_last_words_lead_nobody_on_who_has_gone_elsewhere() {
        use super::super::Talks;
        for in_front in [true, false] {
            let mut talk = chat();
            talk.begins_saying(false);
            talk.send_onward();
            assert!(waits(&mut talk));
            let (route, terminal) = (talk.route.clone(), talk.terminal);
            let mut talks = Talks::default();
            talks.talks.get_mut().push(talk);
            assert!(talks.said(&route, terminal, "also add tests for it", false, in_front));
            assert_eq!(talks.take_wants().iter().any(|want| matches!(want, Want::Onward)), in_front);
            let talk = &mut talks.talks.get_mut()[0];
            assert_eq!(asked(talk), ["send now also add tests for it"]);
            assert!(!talk.wants.iter().any(|want| matches!(want, Want::Onward)));
        }
    }

    #[test]
    fn what_one_began_to_say_before_a_card_came_is_a_message_whatever_is_pressed() {
        let mut talk = chat();
        talk.begins_saying(false);
        // Sent already, by the button.
        talk.dock_press(Press::Send);
        assert_eq!((asked(&talk), waits(&mut talk)), (vec![], true));
        comes(&mut talk, "a1", RUN);
        assert!(!talk.says_to_card());
        assert!(talk.lands("also add tests for it", false));
        assert_eq!(asked(&talk), ["send after also add tests for it"]);
        assert!(talk.open_ask().is_some_and(|ask| ask.id == "a1") && !talk.on_its_way());

        // Its No does not wait for words that are not for it, and takes none.
        let mut talk = chat();
        talk.begins_saying(false);
        comes(&mut talk, "a1", RUN);
        talk.card_press(&no());
        assert_eq!((asked(&talk), waits(&mut talk)), (vec!["a1 no ".to_owned()], false));
        assert!(talk.lands("also add tests for it", false));
        assert_eq!(talk.composer.text(), "also add tests for it");

        // One that is not drawn yet was not in front either.
        let mut talk = chat();
        hears(&mut talk, &tells("a1", RUN, "open"));
        talk.begins_saying(false);
        assert!(!talk.says_to_card() && talk.lands("also add tests for it", true));
        assert_eq!(asked(&talk), ["send after also add tests for it"]);
    }

    #[test]
    fn answer_waits_for_ones_own_words_and_is_for_the_question_they_were_said_to() {
        let mut talk = chat();
        comes(&mut talk, "q1", &question(2));
        talk.begins_saying(false);
        talk.card_press(&Pick::Answer);
        assert!(waits(&mut talk) && talk.asking.as_ref().unwrap().question == 0);
        assert!(talk.lands("a dark green", false));
        let asking = talk.asking.as_ref().unwrap();
        assert_eq!((asking.question, asking.own[0].words.field.value.as_str()), (1, "a dark green"));
        assert!(talk.composer.empty());
        // Back to it while one says the answer to the second.
        talk.asking.as_mut().unwrap().came = None;
        talk.begins_saying(false);
        talk.card_press(&Pick::Back);
        assert!(waits(&mut talk) && talk.lands("and grey", false));
        let asking = talk.asking.as_ref().unwrap();
        assert_eq!((asking.question, asking.own[1].words.field.value.as_str()), (0, "and grey"));
    }

    #[test]
    fn what_was_said_to_a_card_that_has_gone_is_sent_by_nothing() {
        for card in [question(1), RUN.to_owned()] {
            for other in [None, Some(question(1)), Some(RUN.to_owned())] {
                let mut talk = chat();
                comes(&mut talk, "one", &card);
                talk.begins_saying(false);
                hears(&mut talk, &tells("one", &card, "answered"));
                talk.follow_ask();
                if let Some(other) = &other {
                    comes(&mut talk, "two", other);
                }
                // Return was pressed after the words, or the card's button.
                assert!(talk.lands("a dark green", true));
                assert_eq!((asked(&talk), talk.composer.text()), (vec![], "a dark green"), "{card} {other:?}");
                talk.ends_saying();
                assert_eq!(asked(&talk), [""; 0]);
            }
        }
    }
}
