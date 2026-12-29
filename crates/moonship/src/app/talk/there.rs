//! A conversation that goes on in its Terminal, while its chat has the
//! agent's own program there show another one: back to before a message,
//! that undone, or a new one. The conversation has another name after it, by
//! which this window keeps what stands in the field, and it hears of that
//! name twice: in the chat's answer, and from the computer, which tells what
//! each Terminal shows, before the answer or a moment after it. What stands
//! in the field goes over with the conversation, whichever comes first.

use super::view::{Talk, Want};
use crate::app::{connection::Connection, sidebar::Bar};
use crate::chat::open::{Offer, Refusal};
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long after it is over the computer may still tell of it.
const TELLS: Duration = Duration::from_secs(3);

/// What the window keeps of it.
#[derive(Debug, Default)]
pub struct There {
    /// When the last one was over.
    over: Option<Instant>,
    /// The conversation it left, once an answer named the one it shows: the
    /// computer tells of that one until it hears.
    left: Option<String>,
}

/// Whether `request` has the agent's program show another conversation.
fn changes(request: &J) -> bool {
    match request.str("do") {
        Some("rewind" | "undo" | "clear" | "agent") => true,
        Some("send") => request.flag("anew"),
        Some("act") => request.str("action") == Some("undo-agent") || request.str("action") == Some("undo") && request.str("id").is_some_and(|id| id.starts_with("back-")),
        _ => false,
    }
}

impl Talk {
    /// Whether the agent's program is had to show another conversation now,
    /// by this window or by another one or a phone.
    pub(super) fn changing(&self) -> bool {
        self.followed && (self.conv.state.str("going").is_some() || self.asked.iter().any(|(_, request)| changes(request)))
    }

    /// The same, or it was a moment ago.
    pub(super) fn changes_there(&self) -> bool {
        self.changing() || self.there.over.is_some_and(|over| over.elapsed() < TELLS)
    }

    /// Whether the computer tells of no conversation in its Terminal, while
    /// it changes there or a moment after: the chat stays that of the one it
    /// showed, or the answer would find no field.
    pub(super) fn between(&self, route: &Connection, bar: &Bar) -> bool {
        self.route.same(route) && self.changes_there() && bar.talk_of(self.terminal).is_none() && !bar.closes(self.terminal)
    }

    /// It was `changing` before something was heard: over by now, or not.
    pub(super) fn heard_there(&mut self, changing: bool) {
        if changing && !self.changing() {
            self.there.over = Some(Instant::now());
        }
    }

    /// What goes on there, over the field.
    pub(super) fn changing_words(&self) -> Option<&'static str> {
        match self.conv.state.str("going") {
            Some("back") => Some("Going back…"),
            Some("undo") => Some("Undoing…"),
            Some("new") if self.comes_with_a_message() => None,
            Some("new") => Some("Beginning a new conversation…"),
            _ => self.planning_said().then_some("Turning on Plan First…"),
        }
    }

    /// The Terminal shows conversation `now`, as its computer tells.
    pub(super) fn shows_there(&mut self, now: &str) {
        if self.session.as_deref() == Some(now) {
            self.there.left = None;
        } else if self.there.left.as_deref() != Some(now) {
            self.there.left = None;
            self.session = Some(now.to_owned());
            // What was taken out waited in the one before.
            self.taken.clear();
            // Another one, at nobody's word here, has a field of its own:
            // but for what was written for a new one.
            if self.changes_there() || self.composer.anew { self.goes_over() } else { self.conversation_changed() }
        }
    }

    /// The Terminal shows the conversation `answer` names, if it names one.
    pub(super) fn answered_there(&mut self, answer: &J) {
        let Some(now) = answer.str("session").filter(|now| self.followed && self.session.as_deref() != Some(*now)) else { return };
        self.there.left = self.session.replace(now.to_owned());
        self.taken.clear();
        self.goes_over();
    }

    /// What stands in the field stands in that of the conversation shown
    /// now, unless something is kept for that one: each stays its own then.
    fn goes_over(&mut self) {
        self.leave_plans(true);
        if !self.composer.goes_to(self.session.as_deref()) {
            self.conversation_changed();
        }
    }

    /// Says over the field why something cannot be done, with the button
    /// that helps.
    pub(super) fn refuse(&mut self, refusal: Refusal) {
        self.composer.offer = refusal.offer.map(|offer| (offer, refusal.why.clone()));
        self.composer.warning = Some(refusal.why);
    }

    /// The button `answer` has for what stands over the field since.
    pub(super) fn offered(&mut self, answer: &J) {
        if let Some(offer) = answer.str("offer").and_then(Offer::named) {
            self.composer.offer = self.composer.warning.clone().map(|why| (offer, why));
        }
    }

    /// The button beside what is said over the field: other words than those
    /// it came with have none.
    pub(super) fn offer(&self) -> Option<Offer> {
        self.composer.offer.as_ref().filter(|(_, why)| self.composer.warning.as_ref() == Some(why)).map(|(offer, _)| *offer)
    }

    /// A press on it.
    pub(super) fn take_offer(&mut self) {
        let Some(offer) = self.offer() else { return };
        self.composer.warning = None;
        self.wants.push(match offer {
            Offer::Terminal => Want::Terminal(self.terminal),
            Offer::SetUp => Want::SetUp(self.terminal),
        });
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::{asking::tests::heard::hears, line::Heard};
    use super::*;
    use crate::app::{page::Part, sidebar::Rect};

    /// The chat of a Terminal that shows `old`, with words in its field.
    fn chat() -> Talk {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("old"), true);
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e1","chat":"c"}"#.into(), r#"{"n":1,"ready":true,"state":{"can":["back"]}}"#.into()]);
        talk.composer.set("half a thought");
        talk
    }

    fn answer() -> J {
        J::parse(r#"{"re":"k","ok":true,"session":"new"}"#).unwrap()
    }

    /// Whether the field of `talk` is that of the conversation `now` and has
    /// its words still.
    fn holds(talk: &Talk, now: &str) -> bool {
        (talk.session.as_deref(), talk.composer.text()) == (Some(now), "half a thought")
    }

    /// A model that only its Terminal changes: its chip shows that Terminal,
    /// and asks nothing of the chat, which goes on there.
    #[test]
    fn the_chip_of_a_model_changed_only_in_the_terminal_shows_the_terminal() {
        let mut talk = chat();
        hears(&mut talk, &[r#"{"n":2,"ready":true,"state":{"follows":true,"options":[{"id":"model","value":"opus","locked":true}]}}"#.into()]);
        talk.dock_press(crate::app::talk::composer::Press::Model);
        assert!(matches!(talk.wants.pop(), Some(Want::Terminal(1))) && talk.asked.is_empty(), "{:?}", talk.asked);
    }

    /// The computer and the answer both name the conversation the Terminal
    /// shows now, in either order: the words go over once, and the
    /// computer's older word brings nothing back.
    #[test]
    fn the_field_goes_over_with_the_conversation_whoever_tells_of_it_first() {
        // The answer first; the computer tells of the old one until it hears.
        let mut talk = chat();
        talk.ask(J::obj().with("do", "rewind").with("id", "i1"));
        assert!(talk.changing());
        talk.answered_there(&answer());
        assert!(holds(&talk, "new"));
        talk.shows_there("old");
        assert!(holds(&talk, "new"), "an older word of the computer");
        talk.shows_there("new");
        assert!(holds(&talk, "new") && talk.there.left.is_none());
        // The computer first.
        let mut talk = chat();
        talk.ask(J::obj().with("do", "undo"));
        talk.shows_there("new");
        assert!(holds(&talk, "new"));
        talk.answered_there(&answer());
        assert!(holds(&talk, "new"));
        // And only then another one, at the person's own hand in the
        // Terminal: that one is shown.
        talk.shows_there("third");
        assert_eq!(talk.session.as_deref(), Some("third"));
    }

    /// Asked for by another window or a phone, the program says that it
    /// goes back, and the computer names the other conversation a moment
    /// after that is over.
    #[test]
    fn a_going_back_of_another_device_takes_the_field_over_too() {
        let mut talk = chat();
        hears(&mut talk, &[r#"{"state":{"can":["back"],"going":"back"}}"#.into()]);
        assert!(talk.changing() && talk.changing_words() == Some("Going back…"));
        hears(&mut talk, &[r#"{"state":{"can":["back"]}}"#.into()]);
        assert!(!talk.changing() && talk.changes_there());
        talk.shows_there("new");
        assert!(holds(&talk, "new"));
    }

    /// Why something was not done is read whole, also beside a button and in
    /// a narrow column: it stands on as many lines as it needs.
    #[test]
    fn why_something_was_not_done_is_never_cut() {
        let mut talk = chat();
        assert_eq!(talk.notices_height(720., 2.), 0.);
        let why = "Claude Code in Terminal 4 is stopped or behind another program: bring it to the front and try again.";
        talk.refuse(Refusal::offering(why, Offer::Terminal));
        let mut before = 0.;
        for width in [1600., 720., 420., 300.] {
            let high = talk.notices_height(width, 2.);
            assert!(high >= before, "{width}: {high}");
            before = high;
            let (laid, lines) = talk.warned(Rect { width: (width * 2.) as i32, height: 68, ..Rect::default() }, 2.);
            assert_eq!(lines.join(" "), why, "{width}");
            assert!(laid.spots.rect(Part::NoticeButton(0)).is_some(), "{width}");
        }
        assert!(talk.notices_height(1600., 2.) < before);
    }

    /// While its computer does not answer, a chat says so in the window's
    /// words, with the button that leads back, whole at any width; and no
    /// more than once.
    #[test]
    fn a_computer_that_does_not_answer_is_said_over_the_field_with_the_way_back() {
        let mut talk = chat();
        talk.lost = Some("The connection to the chat was lost.".into());
        let one = talk.notices_height(720., 2.);
        for (says, button) in [("studio is not connected.", Some("Connect")), ("Moonship’s background program has ended.", Some("Start Again")), ("studio does not answer. Retrying…", Some("Try Again"))] {
            talk.away = Some((says.into(), button));
            assert_eq!(talk.notices_height(720., 2.), one, "{says}");
            for width in [720., 300., 200.] {
                let (laid, lines) = talk.said_lost(Rect { width: (width * 2.) as i32, height: 68, ..Rect::default() }, 2.);
                assert_eq!((lines.join(" ").trim_end(), laid.spots.rect(Part::NoticeButton(0)).is_some()), (says, button.is_some()), "{width}");
                assert!(!lines.iter().any(|line| line.contains('…')) || says.ends_with('…'), "{width} {lines:?}");
            }
        }
        // Back, and the chat's own line not yet.
        talk.away = None;
        assert_eq!(talk.said_lost(Rect { width: 1440, height: 68, ..Rect::default() }, 2.).1, ["The connection to the chat was lost."]);
    }

    /// A moment without its line is said by nothing: its program begins anew
    /// as its folder is trusted, as it goes on in another one and after an
    /// update. One that stays away is said, until its line is back.
    #[test]
    fn a_line_that_is_back_in_a_moment_is_not_said_to_be_lost() {
        let mut talk = chat();
        let none = talk.notices_height(720., 2.);
        let now = Instant::now();
        let after = |seconds: u64| now + Duration::from_secs(seconds);
        assert_eq!(talk.lost_yet(now), Ok(false));
        talk.hear(vec![Heard::Lost("The connection to the chat was lost.".into())]);
        assert!(talk.lost.is_some() && talk.lost_yet(after(1)).is_err());
        assert_eq!(talk.notices_height(720., 2.), none);
        talk.hear(vec![Heard::Open]);
        assert_eq!((talk.lost_yet(after(10)), talk.notices_height(720., 2.)), (Ok(false), none));
        talk.hear(vec![Heard::Lost("The connection to the chat was lost.".into())]);
        assert_eq!(talk.lost_yet(after(60)), Ok(true));
        assert!(talk.notices_height(720., 2.) > none);
        talk.hear(vec![Heard::Open]);
        assert_eq!(talk.notices_height(720., 2.), none);
    }

    /// The button belongs to the words it came with.
    #[test]
    fn the_button_goes_with_the_words_over_the_field() {
        let mut talk = chat();
        talk.refuse(Refusal::offering("There is unsent text in the Terminal's own prompt.", Offer::Terminal));
        assert_eq!(talk.offer(), Some(Offer::Terminal));
        talk.composer.warning = Some("Not sent.".into());
        assert_eq!(talk.offer(), None);
        // As an answer has it, under the words that came with it.
        talk.composer.warning = Some("Going back in Pi needs Moonship's extension.".into());
        talk.offered(&J::parse(r#"{"error":"Going back in Pi needs Moonship's extension.","offer":"set-up"}"#).unwrap());
        assert_eq!(talk.offer(), Some(Offer::SetUp));
        talk.take_offer();
        assert!(matches!(talk.wants.pop(), Some(Want::SetUp(1))) && talk.composer.warning.is_none() && talk.offer().is_none());
    }
}
