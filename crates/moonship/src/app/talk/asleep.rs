//! The chat of an agent that sleeps in its Terminal. Its last line comes
//! from the computer, one note that changes in its place: it sleeps, and the
//! next message or its button wakes it; it wakes; it did not, and why; it
//! asks something before it can go on. What stands before that line, and
//! what of the chat is off until the agent is awake, is said here.

use super::feed::Act;
use super::model::Item;
use super::view::{Hit, Talk};
use crate::app::{icons::Icon, look::State};

/// The item of an agent that sleeps, through all it says.
const NOTE: &str = "asleep";
/// What the button that wakes it asks for.
const WAKE: &str = "wake";

/// The tone of a note, by which its sign and its ink go: of an agent that
/// sleeps or wakes it is a name of its own, as long as nothing went wrong.
pub(super) fn tone(note: &Item) -> &str {
    match (note.str("of"), note.str("tone")) {
        (of @ ("asleep" | "waking"), "plain") if note.id == NOTE => of,
        (_, tone) => tone,
    }
}

/// What stands before such a note.
pub(super) fn sign(tone: &str, spin: u8) -> Option<Icon> {
    match tone {
        "asleep" => Some(Icon::Moon),
        "waking" => Some(Icon::Spinner(spin)),
        _ => None,
    }
}

impl Talk {
    /// Why the model, and what the agent may do, are not chosen now: it
    /// sleeps, or is on its way awake, in the words of its line.
    pub(super) fn sleeps(&self) -> Option<&str> {
        self.conv.get(NOTE).filter(|note| matches!(note.str("of"), "asleep" | "waking")).map(|note| note.str("text"))
    }

    /// Whether `hit` is a button that does nothing now: an agent is woken at
    /// its computer, which cannot be reached.
    pub(super) fn off(&self, hit: &Hit) -> bool {
        let lost = self.lost.is_some();
        match hit {
            Hit::Act(Act::Note(_, action)) => lost && action == WAKE || super::pulls::news::off(action, lost),
            Hit::Act(Act::Pull(_, does)) => lost && *does != super::pulls::Does::Open,
            Hit::Act(Act::Again(_)) => lost,
            _ => false,
        }
    }
}

/// How the button of a note looks: `lost` while its computer cannot be
/// reached.
pub(super) fn button(action: &str, lost: bool, lit: bool) -> State {
    State::hover(lit).off(lost && action == WAKE || super::pulls::news::off(action, lost))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::composer::Press;
    use super::super::feed::{Body, Cache, Opened, build};
    use super::super::view::Want;
    use super::*;
    use crate::chat::js::J;

    /// The note as the computer tells it.
    fn note(of: &str, tone: &str, text: &str, buttons: &str) -> String {
        format!(r#"{{"set":[{{"id":"asleep","kind":"note","of":"{of}","tone":"{tone}","text":"{text}","actions":[{buttons}]}}]}}"#)
    }

    fn drawn(talk: &Talk) -> (String, Vec<(String, String)>) {
        let built = build(&talk.conv, &mut Cache::default(), &Opened::default(), 600., 0.);
        let Body::Note { tone, actions, .. } = &built.rows.last().unwrap().body else { panic!("{:?}", built.rows) };
        (tone.clone(), actions.clone())
    }

    /// Each state has its own sign; a note of another kind, or of an agent
    /// that sleeps no more, has none of them.
    #[test]
    fn a_sleeper_has_the_moon_a_waking_one_the_ring_and_a_failed_one_the_red_sign() {
        let mut talk = chat();
        assert!(talk.sleeps().is_none());
        hears(&mut talk, &[note("asleep", "plain", "Asleep. Your next message wakes it.", r#"{"id":"wake","name":"Wake"}"#)]);
        assert_eq!(drawn(&talk), ("asleep".to_owned(), vec![("wake".to_owned(), "Wake".to_owned())]));
        assert_eq!((sign("asleep", 3), talk.sleeps()), (Some(Icon::Moon), Some("Asleep. Your next message wakes it.")));
        hears(&mut talk, &[note("waking", "plain", "Waking Codex…", "")]);
        assert_eq!(drawn(&talk), ("waking".to_owned(), vec![]));
        assert_eq!((sign("waking", 3), talk.sleeps()), (Some(Icon::Spinner(3)), Some("Waking Codex…")));
        hears(&mut talk, &[note("asleep", "bad", "Codex did not wake: Its folder is no longer there.", r#"{"id":"wake","name":"Try Again"},{"id":"terminal","name":"Show Terminal"}"#)]);
        assert_eq!((drawn(&talk).0.as_str(), drawn(&talk).1.len(), sign("bad", 0)), ("bad", 2, None));
        assert_eq!(talk.sleeps(), Some("Codex did not wake: Its folder is no longer there."));
        // What it asks is asked by one that is awake.
        hears(&mut talk, &[note("asks", "plain", "Codex asks something in the Terminal.", r#"{"id":"terminal","name":"Show Terminal"}"#)]);
        assert_eq!((drawn(&talk).0.as_str(), sign("plain", 0), talk.sleeps()), ("plain", None, None));
        hears(&mut talk, &[r#"{"gone":["asleep"]}"#.into(), r#"{"set":[{"id":"n","kind":"note","of":"asleep","tone":"plain","text":"Another."}]}"#.into()]);
        assert_eq!((drawn(&talk).0.as_str(), talk.sleeps()), ("plain", None));
    }

    /// The button asks the computer, and is off while that is away; its
    /// Terminal can still be shown.
    #[test]
    fn it_is_woken_at_its_computer_and_not_while_that_is_away() {
        let mut talk = chat();
        hears(&mut talk, &[note("asleep", "bad", "Codex did not wake: It said nothing for a minute.", r#"{"id":"wake","name":"Try Again"},{"id":"terminal","name":"Show Terminal"}"#)]);
        let [wake, terminal] = [WAKE, super::super::view::TERMINAL].map(|action| Hit::Act(Act::Note(NOTE.into(), action.into())));
        assert!(!talk.off(&wake) && !button(WAKE, false, true).off);
        talk.press(&wake);
        let asked: Vec<String> = talk.asked.iter().map(|(_, request)| request.text()).collect();
        let request = J::parse(&asked[0]).unwrap();
        assert_eq!((asked.len(), request.str("do"), request.str("id"), request.str("action")), (1, Some("act"), Some("asleep"), Some("wake")), "{asked:?}");
        talk.hear(vec![super::super::line::Heard::Lost("The connection to the chat was lost.".into())]);
        assert!(talk.off(&wake) && button(WAKE, true, true).off);
        assert!(!talk.off(&terminal) && !button(super::super::view::TERMINAL, true, true).off);
    }

    /// That its plan is used up, and that it goes on at the reset, stands over
    /// the field with the way to have it so and to take it back, also over a
    /// Terminal's chat and while its agent sleeps.
    #[test]
    fn that_it_goes_on_later_is_said_and_taken_back_while_it_sleeps() {
        let mut talk = chat();
        talk.followed = true;
        let state = |more: &str, case: &str| format!(r#"{{"state":{{"follows":true,"phase":"quiet","usedUp":{{"until":4102444800000}},{more}"planStop":{{"case":"{case}","until":4102444800000,"limit":"5-hour limit"}}}}}}"#);
        hears(&mut talk, &[state("", "used-up"), note("asleep", "plain", "Asleep. Your next message wakes it.", r#"{"id":"wake","name":"Wake"}"#)]);
        assert!(talk.going_shown() && talk.going_forms().0[0].starts_with("Its 5-hour limit is used up until "));
        hears(&mut talk, &[state(r#""goOn":{"at":4102444800000},"#, "goes-on")]);
        let (words, _, ways) = talk.going_forms();
        assert!(talk.going_shown() && words[1].starts_with("Goes on ") && talk.sleeps().is_some(), "{words:?}");
        assert_eq!(ways[0].1, "Don't Go On");
    }

    /// The model of an agent in its Terminal is chosen there, by a press that
    /// shows the Terminal: not of one that sleeps, whose chip says why it is
    /// off.
    #[test]
    fn a_press_on_its_model_does_not_open_its_terminal() {
        let mut talk = chat();
        hears(&mut talk, &[r#"{"state":{"follows":true,"can":["queue","images","steer"],"options":[{"id":"model","shown":"GPT-6","locked":true}]}}"#.into()]);
        let model = |talk: &mut Talk| {
            talk.wants.clear();
            talk.dock_press(Press::Model);
            assert!(talk.asked.is_empty(), "{:?}", talk.asked);
            talk.wants.iter().filter(|want| matches!(want, Want::Terminal(_))).count()
        };
        assert_eq!(model(&mut talk), 1);
        assert!(talk.model_tip().unwrap().ends_with("(Show Terminal)"));
        hears(&mut talk, &[note("asleep", "plain", "Asleep. Your next message wakes it.", r#"{"id":"wake","name":"Wake"}"#)]);
        assert_eq!(model(&mut talk), 0);
        assert_eq!(talk.model_tip().as_deref(), Some("Asleep. Your next message wakes it."));
        hears(&mut talk, &[note("waking", "plain", "Waking Codex…", "")]);
        assert_eq!((model(&mut talk), talk.model_tip().as_deref()), (0, Some("Waking Codex…")));
        hears(&mut talk, &[r#"{"gone":["asleep"]}"#.into()]);
        assert_eq!(model(&mut talk), 1);
    }
}
