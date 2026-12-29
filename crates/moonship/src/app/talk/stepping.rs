//! What stands under the field, chosen with keys: the menu of the model and
//! that of what the agent may do, the next of what it may do, and how hard
//! it thinks, a level at a time. A few quick steps are one choice: the chip
//! says each at once, and the level they end at is asked for a moment after
//! the last, or before a message goes that is to be thought about so.

use super::access::{Access, shut};
use super::composer::Press;
use super::view::Talk;
use crate::app::menus::Command;
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long after a step another still belongs to it.
const GATHERS: Duration = Duration::from_millis(500);
/// How long the level stands out after a step, by which one sees what the
/// key did.
const STANDS_OUT: Duration = Duration::from_millis(1600);

/// A level stepped to.
#[derive(Debug, Clone)]
pub struct Level {
    value: String,
    shown: String,
    /// When the last step was.
    at: Instant,
    /// The key it was asked for with, empty where the agent had it already;
    /// none while further steps may come.
    key: Option<String>,
    /// Whether it was drawn since it stands out no more.
    faded: bool,
}

impl Talk {
    /// A command for what stands under the field. What cannot be done now
    /// says over the field why.
    pub(super) fn by_key(&mut self, command: Command) {
        let done = match command {
            Command::ChooseModel => self.may_choose("model").map(|()| self.dock_press(Press::Model)),
            Command::LessEffort => self.step_effort(false),
            Command::MoreEffort => self.step_effort(true),
            Command::ChooseAccess => self.may_choose("mode").map(|()| self.dock_press(if Access::of(&self.chosen_state()).is_some() { Press::Access } else { Press::Mode })),
            Command::NextAccess => self.may_choose("mode").and_then(|()| if self.next_access() { Ok(()) } else { Err(format!("{} has nothing else to choose here.", self.conv.agent_name())) }),
            _ => Ok(()),
        };
        if let Err(why) = done {
            self.composer.warning = Some(why);
        }
    }

    /// An option as it is for what stands in the field: for the conversation,
    /// or for the waiting message that is changed there.
    fn offered_option(&self, id: &str) -> Option<J> {
        self.chosen_state().arr("options").iter().find(|option| option.str("id") == Some(id)).cloned()
    }

    /// Whether option `id` can be chosen now, or why not, in a sentence.
    fn may_choose(&self, id: &str) -> Result<(), String> {
        let what = match id {
            "mode" => "what it may do",
            id => id,
        };
        let name = self.conv.agent_name();
        let offered = self.offered_option(id);
        match &offered {
            Some(option) if !shut(option) => return Ok(()),
            // As the tip of its chip says it, with what it is about.
            Some(option) if let Some(why) = option.str("why") => {
                return Err(match why.strip_prefix("Once ") {
                    Some(when) if id == "mode" => format!("What it may do can be changed once {when}"),
                    Some(when) => format!("The {what} can be changed once {when}"),
                    None => why.to_owned(),
                });
            }
            _ => {}
        }
        if let Some(asleep) = self.sleeps() {
            return Err(asleep.to_owned());
        }
        if self.helper() {
            return Err(format!("A Helper keeps the {} it was opened with.", if id == "mode" { "access" } else { what }));
        }
        Err(match (&offered, id) {
            (None, "effort") if let Some(model) = self.offered_option("model").and_then(|model| model.str("shown").map(str::to_owned)).filter(|model| !model.is_empty()) => format!("{model} has no levels of effort to choose."),
            _ if self.conv.state.flag("follows") => format!("Choose {} in its Terminal.", if id == "mode" { what.to_owned() } else { format!("the {what}") }),
            _ => format!("{name} chooses {} itself.", if id == "mode" { what.to_owned() } else { format!("its {what}") }),
        })
    }

    /// The level stepped to, until the agent has it.
    fn level_comes(&self) -> Option<&Level> {
        self.level.as_ref().filter(|level| level.key.as_ref().is_none_or(|key| self.asked.iter().any(|(asked, _)| asked == key)))
    }

    /// What the chip says of the effort where that was stepped to just now,
    /// and whether it stands out still.
    pub(super) fn level_shown(&self) -> Option<(&str, bool)> {
        let level = self.level.as_ref()?;
        let stands_out = level.at.elapsed() < STANDS_OUT;
        (stands_out || self.level_comes().is_some()).then_some((level.shown.as_str(), stands_out))
    }

    /// The effort a level `up` or down. At the last one it stays, and stands
    /// out all the same.
    fn step_effort(&mut self, up: bool) -> Result<(), String> {
        // The one before it is on its way in: from there one goes on.
        let coming = self.level_comes().cloned();
        if coming.is_none() {
            self.may_choose("effort")?;
        }
        let Some(option) = self.offered_option("effort") else { return self.may_choose("effort") };
        let choices: Vec<(&str, &str)> = option.arr("choices").iter().filter_map(|choice| Some((choice.str("id")?, choice.str("name")?))).collect();
        let levels: Vec<String> = choices.iter().map(|(id, _)| (*id).to_owned()).collect();
        // While none was chosen, from the model's own.
        let holds = option.str("value").filter(|value| !value.is_empty()).or(option.str("own")).unwrap_or_default().to_owned();
        let now = coming.as_ref().map_or(holds, |level| level.value.clone());
        let level = match crate::models::stepped(&levels, &now, "", up) {
            Some(value) => {
                let shown = choices.iter().find(|(id, _)| *id == value).map_or(value.as_str(), |(_, name)| name).to_owned();
                Level { value, shown, at: Instant::now(), key: None, faded: false }
            }
            None => match coming {
                Some(level) => Level { at: Instant::now(), faded: false, ..level },
                None => Level { value: now, shown: option.str("shown").unwrap_or_default().to_owned(), at: Instant::now(), key: Some(String::new()), faded: false },
            },
        };
        self.level = Some(level);
        self.waker.wake_after(GATHERS + Duration::from_millis(5));
        Ok(())
    }

    /// Asks for the level stepped to once no further step came for a moment,
    /// or at once, `now`. Whether to draw again, and when to look again.
    pub(super) fn settle_level(&mut self, now: bool) -> (bool, Option<Duration>) {
        let Some(level) = &self.level else { return (false, None) };
        let since = level.at.elapsed();
        if level.key.is_none() {
            if !now && since < GATHERS {
                return (false, Some(GATHERS - since));
            }
            let value = level.value.clone();
            // Up and down again asks for nothing; nor does a level that is
            // offered no more, as of another model chosen meanwhile.
            let asks = self.offered_option("effort").is_some_and(|option| option.str("value") != Some(value.as_str()) && option.arr("choices").iter().any(|choice| choice.str("id") == Some(value.as_str())));
            let key = if asks { self.choose("effort", &value) } else { String::new() };
            if let Some(level) = &mut self.level {
                level.key = Some(key);
            }
        }
        if since < STANDS_OUT {
            return (false, Some(STANDS_OUT - since));
        }
        if self.level_comes().is_none() {
            self.level = None;
            return (true, None);
        }
        (self.level.as_mut().is_some_and(|level| !std::mem::replace(&mut level.faded, true)), None)
    }

    /// The level asked for by `key` was refused: the chip says again what
    /// holds.
    pub(super) fn level_refused(&mut self, key: &str) {
        self.level.take_if(|level| level.key.as_deref() == Some(key));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::view::Want;
    use super::*;

    /// A state of the chat with these options.
    fn options(options: &str) -> String {
        format!(r#"{{"state":{{"options":[{options}]}}}}"#)
    }

    fn effort(value: &str, more: &str) -> String {
        let choices: Vec<String> = [("low", "Low"), ("medium", "Medium"), ("high", "High"), ("max", "Max")].iter().map(|(id, name)| format!(r#"{{"id":"{id}","name":"{name}"}}"#)).collect();
        let shown = choices.iter().find(|choice| choice.contains(&format!(r#""id":"{value}""#))).map_or(String::new(), |choice| J::parse(choice).unwrap().str("name").unwrap().to_owned());
        format!(r#"{{"id":"effort","name":"Effort","value":"{value}","shown":"{shown}","choices":[{}]{more}}}"#, choices.join(","))
    }

    fn model(more: &str) -> String {
        format!(r#"{{"id":"model","name":"Model","value":"opus","shown":"Opus 5.6","choices":[{{"id":"opus","name":"Opus 5.6"}}]{more}}}"#)
    }

    /// What was asked for, without the keys.
    fn told(talk: &Talk) -> Vec<(String, String)> {
        let of = |request: &J| Some((request.str("id")?.to_owned(), request.str("value")?.to_owned()));
        talk.asked.iter().filter(|(_, request)| request.str("do") == Some("option")).filter_map(|(_, request)| of(request)).collect()
    }

    fn passes(talk: &mut Talk, time: Duration) {
        let level = talk.level.as_mut().unwrap();
        level.at = level.at.checked_sub(time).unwrap();
    }

    fn said(talk: &Talk) -> Option<(String, bool)> {
        talk.level_shown().map(|(shown, out)| (shown.to_owned(), out))
    }

    /// Two quick steps are one choice, which the chip says at once; it goes
    /// a moment after the last, and stands out for a little longer.
    #[test]
    fn quick_steps_are_one_choice() {
        let mut talk = chat();
        hears(&mut talk, &[options(&effort("low", ""))]);
        talk.by_key(Command::MoreEffort);
        assert_eq!((said(&talk), told(&talk)), (Some(("Medium".into(), true)), vec![]));
        talk.by_key(Command::MoreEffort);
        assert_eq!((said(&talk), talk.settle_level(false).1.is_some(), told(&talk)), (Some(("High".into(), true)), true, vec![]));
        passes(&mut talk, GATHERS);
        assert!(talk.settle_level(false).1.is_some());
        assert_eq!(told(&talk), [("effort".to_owned(), "high".to_owned())]);
        // It is asked for once.
        talk.settle_level(false);
        assert_eq!(told(&talk).len(), 1);
        // Until the agent has it, the chip says it, and a further step goes
        // on from there, though nothing can be chosen meanwhile.
        hears(&mut talk, &[options(&effort("low", r#","why":"Once it is quiet.""#))]);
        passes(&mut talk, STANDS_OUT);
        assert_eq!((talk.settle_level(false), said(&talk)), ((true, None), Some(("High".into(), false))));
        talk.by_key(Command::MoreEffort);
        assert_eq!((said(&talk), talk.composer.warning.clone()), (Some(("Max".into(), true)), None));
        // At the last one it stays, and stands out.
        passes(&mut talk, STANDS_OUT);
        talk.by_key(Command::MoreEffort);
        assert_eq!(said(&talk), Some(("Max".into(), true)));
    }

    /// Up and down again asks for nothing, and so does a level at the end.
    #[test]
    fn what_holds_already_is_not_asked_for() {
        let mut talk = chat();
        hears(&mut talk, &[options(&effort("medium", ""))]);
        talk.by_key(Command::MoreEffort);
        talk.by_key(Command::LessEffort);
        assert_eq!(said(&talk), Some(("Medium".into(), true)));
        passes(&mut talk, STANDS_OUT);
        assert_eq!((talk.settle_level(false), said(&talk), told(&talk)), ((true, None), None, vec![]));
        hears(&mut talk, &[options(&effort("max", ""))]);
        talk.by_key(Command::MoreEffort);
        assert_eq!(said(&talk), Some(("Max".into(), true)));
        passes(&mut talk, STANDS_OUT);
        assert_eq!((talk.settle_level(false), said(&talk), told(&talk)), ((true, None), None, vec![]));
    }

    /// A message is thought about as hard as the chip says when it goes.
    #[test]
    fn the_level_goes_before_the_message() {
        let mut talk = chat();
        hears(&mut talk, &[options(&effort("low", ""))]);
        talk.by_key(Command::MoreEffort);
        talk.composer.set("Mend the parser");
        assert!(talk.send(false));
        let did: Vec<&str> = talk.asked.iter().filter_map(|(_, request)| request.str("do")).filter(|does| matches!(*does, "option" | "send")).collect();
        assert_eq!(did, ["option", "send"]);
    }

    /// Refused, the chip says again what holds, and the field says why.
    #[test]
    fn a_level_that_is_refused_goes() {
        let mut talk = chat();
        hears(&mut talk, &[options(&effort("low", ""))]);
        talk.by_key(Command::MoreEffort);
        talk.settle_level(true);
        let (key, request) = talk.asked.iter().find(|(_, request)| request.str("do") == Some("option")).cloned().unwrap();
        talk.asked.retain(|(asked, _)| *asked != key);
        talk.answered(&request, &J::obj().with("answer", key.as_str()).with("error", "Answer what it asks first."));
        assert_eq!((said(&talk), talk.composer.warning.as_deref()), (None, Some("Answer what it asks first.")));
    }

    /// What cannot be chosen says why, and asks for nothing.
    #[test]
    fn what_cannot_be_chosen_says_why() {
        let mut talk = chat();
        let mut why = |options: &str, command: Command| {
            hears(&mut talk, &[self::options(options)]);
            (talk.composer.warning, talk.level) = (None, None);
            talk.wants.clear();
            talk.by_key(command);
            assert_eq!((told(&talk), talk.wants.len()), (vec![], 0));
            talk.composer.warning.clone().unwrap()
        };
        assert_eq!(why(&effort("low", r#","why":"Once it is quiet.""#), Command::MoreEffort), "The effort can be changed once it is quiet.");
        assert_eq!(why(&model(r#","why":"Asking Claude Code for its models…""#), Command::ChooseModel), "Asking Claude Code for its models…");
        assert_eq!(why(&model(""), Command::LessEffort), "Opus 5.6 has no levels of effort to choose.");
        assert!(why("", Command::ChooseModel).ends_with("chooses its model itself."));
        assert!(why("", Command::NextAccess).ends_with("chooses what it may do itself."));
        // And what can opens its menu.
        hears(&mut talk, &[options(&model(""))]);
        talk.composer.warning = None;
        talk.by_key(Command::ChooseModel);
        assert!(matches!(&talk.wants[..], [Want::Menu(_, of, _)] if of == "model") && talk.composer.warning.is_none());
    }
}
