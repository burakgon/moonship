//! What a waiting message goes with, while it is changed in the field
//! (0.52): the chips beside the field and their menus show and choose the
//! model, the effort and what the agent may do for that message alone, as
//! they will hold once it goes. Until then the conversation keeps its own,
//! and Esc leaves the message with what it had.

use super::view::Talk;
use crate::chat::js::J;
use crate::models::{effort_label_of, levels_told};
use std::borrow::Cow;

/// What is chosen for one message, in the order it is said in.
const CHOICES: [&str; 3] = ["model", "effort", "mode"];

fn choice<'a>(of: &'a [J], id: &str) -> Option<&'a J> {
    of.iter().find(|one| one.str("id") == Some(id))
}

/// What the message `item` goes with, as its row says it: "with Opus · High".
pub(super) fn said(item: &J) -> Option<String> {
    let words: Vec<String> = CHOICES
        .iter()
        .filter_map(|id| {
            let one = choice(item.arr("options"), id)?;
            let name = one.str("shown").or(one.str("value")).filter(|name| !name.is_empty())?;
            Some(if *id == "mode" { super::access::named(name) } else { crate::app::text_field::visible(name).into() })
        })
        .collect();
    (!words.is_empty()).then(|| format!("with {}", words.join(" · ")))
}

/// `state` as it is once `chosen` holds in it. An agent that works takes
/// nothing now, which keeps nobody from choosing for a message that waits.
fn laid_over(state: &J, chosen: &[J]) -> J {
    let agent = state.str("agent").unwrap_or_default();
    let mut options = state.arr("options").to_vec();
    for option in options.iter_mut().filter(|option| !option.flag("locked")) {
        option.remove("why");
    }
    for id in CHOICES {
        let Some(one) = choice(chosen, id) else { continue };
        let value = one.str("value").unwrap_or_default();
        let Some(at) = options.iter().position(|option| option.str("id") == Some(id)) else { continue };
        let row = choice(options[at].arr("choices"), value).cloned();
        let was = options[at].str("value").unwrap_or_default().to_owned();
        let name = row.as_ref().and_then(|row| row.str("name")).or(one.str("shown")).unwrap_or(value).to_owned();
        let levels: Option<Vec<String>> = levels_told(&options[at], value).filter(|_| id == "model" && was != value).map(|levels| levels.iter().filter_map(J::as_str).map(str::to_owned).collect());
        options[at].set("value", value);
        options[at].set("shown", name);
        // How hard it thinks is a level of the model's: the one that holds,
        // where the other model has it too.
        if let Some(levels) = levels {
            let effort = options.iter().position(|option| option.str("id") == Some("effort")).map(|at| options.remove(at));
            if !levels.is_empty() {
                let held = effort.as_ref().and_then(|effort| effort.str("value")).filter(|held| levels.iter().any(|level| level == held)).unwrap_or_default();
                let choices = levels.iter().map(|level| J::obj().with("id", level.as_str()).with("name", effort_label_of(agent, level))).collect();
                let shown = if held.is_empty() { String::new() } else { effort_label_of(agent, held) };
                options.push(J::obj().with("id", "effort").with("name", "Effort").with("value", held).with("shown", shown).with("choices", J::Arr(choices)));
            }
        } else if id == "mode" {
            // What it goes back to, once a plan is agreed.
            match row.is_some_and(|row| row.flag("plan")) {
                false => drop(options[at].remove("before")),
                true if was != value => options[at].set("before", was),
                true => {}
            }
        }
    }
    state.clone().with("options", J::Arr(options))
}

impl Talk {
    /// The waiting message in the field, and what was chosen for it: none
    /// where its program lets it go with nothing of its own.
    fn chooses_for(&self) -> Option<(&str, &[J])> {
        Some((self.composer.changes()?, self.composer.goes_with.as_deref()?))
    }

    /// What the waiting message `id` goes with, as it comes into the field.
    pub(super) fn goes_with(&self, id: &str) -> Option<Vec<J>> {
        self.can("options").then(|| self.conv.get(id).map(|item| item.j.arr("options").to_vec()).unwrap_or_default())
    }

    /// The state as it is once those that wait before `id` went, each with
    /// its own.
    fn state_before(&self, id: &str) -> J {
        let before = self.queued().into_iter().map(|(other, _)| other).take_while(|other| other != id);
        let own = before.filter_map(|other| self.conv.get(&other)).map(|item| item.j.arr("options"));
        own.fold(laid_over(&self.told_of(), &[]), |state, own| laid_over(&state, own))
    }

    /// The conversation's state, with whose it is.
    fn told_of(&self) -> J {
        self.conv.state.clone().with("agent", self.conv.hello.str("agent").unwrap_or_default())
    }

    /// The state that the chips of the field and their menus are read from.
    pub(crate) fn chosen_state(&self) -> Cow<'_, J> {
        match self.chooses_for() {
            Some((id, own)) => Cow::Owned(laid_over(&self.state_before(id), own)),
            None => Cow::Borrowed(&self.conv.state),
        }
    }

    /// `value` of the option `option` is chosen for the waiting message in the
    /// field: whether there is one. What it would go with anyhow is no choice
    /// of its own.
    pub(super) fn choose_for_it(&mut self, option: &str, value: &str) -> bool {
        let Some((id, own)) = self.chooses_for().filter(|_| CHOICES.contains(&option)) else { return false };
        let before = self.state_before(id);
        let mut own: Vec<J> = own.iter().filter(|one| one.str("id") != Some(option)).cloned().collect();
        if option == "model" {
            // The level chosen with the model before stays where this one has
            // it.
            let model = J::obj().with("id", option).with("value", value);
            let levels = laid_over(&before, &[model]);
            let has = |level: &str| choice(levels.arr("options"), "effort").is_some_and(|effort| effort.arr("choices").is_empty() || choice(effort.arr("choices"), level).is_some());
            own.retain(|one| one.str("id") != Some("effort") || one.str("value").is_some_and(has));
        }
        let there = laid_over(&before, &own);
        if let Some(there) = choice(there.arr("options"), option).filter(|there| there.str("value") != Some(value)) {
            let name = choice(there.arr("choices"), value).and_then(|row| row.str("name")).unwrap_or(value);
            own.push(J::obj().with("id", option).with("value", value).with("shown", name));
        }
        own.sort_by_key(|one| CHOICES.iter().position(|id| one.str("id") == Some(id)));
        self.composer.goes_with = Some(own);
        self.composer.keep();
        true
    }

    /// The waiting message is in the field no more: a level stepped to for it
    /// alone is nobody else's.
    pub(super) fn no_level_of_its_own(&mut self) {
        if self.composer.goes_with.take().is_some() {
            self.level = None;
        }
    }

    /// `request`, which puts the message in the field back where it waits,
    /// with what was chosen for it.
    pub(super) fn with_its_choices(&self, request: J) -> J {
        let Some((_, own)) = self.chooses_for() else { return request };
        request.with("options", J::Arr(own.iter().map(|one| J::obj().with("id", one.str("id").unwrap_or_default()).with("value", one.str("value").unwrap_or_default())).collect()))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::composer::Press;
    use super::*;
    use crate::app::menus::Command;

    /// A chat whose agent works, with two messages that wait: what each goes
    /// with, and what the chat's program can.
    fn works(can: &str, goes_with: [&str; 2]) -> Talk {
        let mut talk = chat();
        let waits = |id: &str, options: &str| format!(r#"{{"set":[{{"id":"{id}","kind":"user","at":1,"text":"Message {id}","state":"waiting","options":[{options}]}}]}}"#);
        let why = r#""why":"Once it is quiet.""#;
        let state = format!(
            r#"{{"state":{{"phase":"running","turn":"t1","queue":["w1","w2"],"can":["change","move","steer","stop"{can}],"options":[
            {{"id":"model","name":"Model","value":"haiku","shown":"Haiku",{why},"choices":[{{"id":"opus","name":"Opus","efforts":["low","high","max"]}},{{"id":"haiku","name":"Haiku","efforts":["low","high"]}},{{"id":"old","name":"Old"}}]}},
            {{"id":"effort","name":"Effort","value":"high","shown":"High",{why},"choices":[{{"id":"low","name":"Low"}},{{"id":"high","name":"High"}}]}},
            {{"id":"mode","name":"Mode","value":"default","shown":"Ask before edits",{why},"choices":[{{"id":"default","name":"Ask before edits","access":"ask"}},{{"id":"acceptEdits","name":"Accept edits","access":"edits"}},{{"id":"plan","name":"Plan first","plan":true}}]}}]}}}}"#
        );
        hears(&mut talk, &[waits("w1", goes_with[0]), waits("w2", goes_with[1]), state]);
        talk
    }

    const OPUS_AT_MOST: &str = r#"{"id":"model","value":"opus","shown":"Opus"},{"id":"effort","value":"max","shown":"Max"}"#;

    /// What the chips and their menus say: the value of each option, and the
    /// efforts there are.
    fn chips(talk: &Talk) -> (Vec<String>, Vec<String>) {
        let state = talk.chosen_state();
        let options = state.arr("options");
        assert!(options.iter().all(|option| option.str("why").is_none()), "{}", state.text());
        let efforts = choice(options, "effort").map(|effort| effort.arr("choices").iter().filter_map(|one| one.str("id")).map(str::to_owned).collect()).unwrap_or_default();
        (CHOICES.iter().filter_map(|id| choice(options, id)?.str("shown")).map(str::to_owned).collect(), efforts)
    }

    fn own(talk: &Talk) -> Vec<String> {
        talk.composer.goes_with.iter().flatten().map(|one| format!("{} {}", one.str("id").unwrap(), one.str("value").unwrap())).collect()
    }

    /// The last thing the chat's program was asked, without its key.
    fn asked(talk: &Talk) -> String {
        let mut request = talk.asked.last().unwrap().1.clone();
        request.remove("key");
        request.text()
    }

    /// The model, the effort and what the agent may do are the message's
    /// while it is in the field: the agent that works is asked nothing, and
    /// the conversation has its own again as the message is back.
    #[test]
    fn what_is_chosen_with_a_waiting_message_in_the_field_is_for_that_message_alone() {
        let mut talk = works(r#","options""#, ["", ""]);
        let shut = |talk: &Talk| talk.not_now("model").is_some();
        assert!(shut(&talk));
        talk.dock_press(Press::Edit("w1".into()));
        assert!(!shut(&talk));
        assert_eq!(chips(&talk), (vec!["Haiku".into(), "High".into(), "Ask before edits".into()], vec!["low".into(), "high".into()]));
        // The other model has the effort that holds, and one more.
        assert_eq!(talk.choose("model", "opus"), "");
        assert_eq!(chips(&talk), (vec!["Opus".into(), "High".into(), "Ask before edits".into()], vec!["low".into(), "high".into(), "max".into()]));
        talk.choose("effort", "max");
        assert!(talk.next_access());
        assert_eq!(own(&talk), ["model opus", "effort max", "mode acceptEdits"]);
        assert!(asked(&talk).starts_with(r#"{"do":"change""#), "{}", asked(&talk));
        assert!(talk.send(false));
        assert_eq!(asked(&talk), r#"{"do":"edit","id":"w1","text":"Message w1","files":[],"options":[{"id":"model","value":"opus"},{"id":"effort","value":"max"},{"id":"mode","value":"acceptEdits"}]}"#);
        assert!(shut(&talk) && choice(talk.chosen_state().arr("options"), "model").unwrap().str("shown") == Some("Haiku"));
    }

    /// Esc leaves it with what it had, and what is only looked at is no
    /// choice of its own: it goes with what the conversation has by then.
    #[test]
    fn what_a_message_would_go_with_anyhow_is_no_choice_of_its_own() {
        let mut talk = works(r#","options""#, ["", OPUS_AT_MOST]);
        talk.dock_press(Press::Edit("w1".into()));
        for (option, value, are) in [("model", "opus", &["model opus"][..]), ("model", "haiku", &[]), ("mode", "plan", &["mode plan"]), ("mode", "default", &[]), ("effort", "low", &["effort low"])] {
            talk.choose(option, value);
            assert_eq!(own(&talk), are, "{option} {value}");
        }
        // The level goes where the other model has none such.
        talk.choose("model", "old");
        assert_eq!((own(&talk), chips(&talk)), (vec!["model old".to_owned()], (vec!["Old".into(), "Ask before edits".into()], Vec::new())));
        talk.dock_press(Press::Edit("w2".into()));
        talk.put_back();
        assert_eq!(asked(&talk), r#"{"do":"change","id":"w1","end":true}"#);
        assert_eq!(said(&talk.conv.get("w1").unwrap().j), None);
        assert_eq!(said(&talk.conv.get("w2").unwrap().j).as_deref(), Some("with Opus · Max"));
    }

    /// What is chosen for one that waits holds from then on: the next goes
    /// with it as well, unless it is given its own.
    #[test]
    fn a_message_behind_one_with_choices_of_its_own_goes_with_those() {
        let mut talk = works(r#","options""#, [OPUS_AT_MOST, ""]);
        talk.dock_press(Press::Edit("w2".into()));
        assert_eq!(chips(&talk), (vec!["Opus".into(), "Max".into(), "Ask before edits".into()], vec!["low".into(), "high".into(), "max".into()]));
        talk.choose("model", "opus");
        assert_eq!(own(&talk), Vec::<String>::new());
        talk.choose("model", "haiku");
        assert_eq!((own(&talk), chips(&talk).0), (vec!["model haiku".to_owned()], vec!["Haiku".into(), String::new(), "Ask before edits".into()]));
    }

    /// So are the keys that go a level of effort up and down: one stepped to a
    /// moment before the message came into the field is the conversation's,
    /// and one stepped to for a message that was put back is nobody's.
    #[test]
    fn the_keys_for_the_effort_are_for_the_waiting_message_in_the_field() {
        let mut talk = works(r#","options""#, ["", ""]);
        talk.dock_press(Press::Edit("w1".into()));
        talk.by_key(Command::LessEffort);
        assert!(talk.send(false));
        assert_eq!(asked(&talk), r#"{"do":"edit","id":"w1","text":"Message w1","files":[],"options":[{"id":"effort","value":"low"}]}"#);
        talk.dock_press(Press::Edit("w2".into()));
        talk.by_key(Command::LessEffort);
        talk.put_back();
        talk.settle_level(true);
        assert!(talk.level.is_none() && talk.asked.iter().all(|(_, request)| request.str("do") != Some("option")));
    }

    /// It is kept with the draft: a window that opens anew has it.
    #[test]
    fn what_was_chosen_for_a_waiting_message_outlives_the_window() {
        let mut talk = works(r#","options""#, ["", ""]);
        talk.dock_press(Press::Edit("w1".into()));
        talk.choose("mode", "plan");
        let kept = J::parse(&talk.composer.whole().text()).unwrap();
        let mut next = works(r#","options""#, ["", ""]);
        next.composer.take(&kept);
        assert_eq!((next.composer.changes(), own(&next)), (Some("w1"), vec!["mode plan".to_owned()]));
        // The chip says that it plans, and what it goes back to.
        let state = next.chosen_state().into_owned();
        assert_eq!(super::super::access::Access::of(&state).unwrap().said(), "Ask Before Edits · Plan First");
    }

    /// A chat's program from before 0.52 has a model for the conversation
    /// alone: what is chosen goes there, as ever.
    #[test]
    fn a_program_of_before_is_asked_for_the_conversation() {
        let mut talk = works("", ["", ""]);
        talk.dock_press(Press::Edit("w1".into()));
        assert!(talk.not_now("model").is_some() && talk.composer.goes_with.is_none());
        assert!(!talk.choose("mode", "plan").is_empty());
        assert_eq!(asked(&talk), r#"{"do":"option","id":"mode","value":"plan"}"#);
        talk.send(false);
        assert_eq!(asked(&talk), r#"{"do":"edit","id":"w1","text":"Message w1","files":[]}"#);
    }

    /// Its row says what it goes with, in Moonship's words for each.
    #[test]
    fn a_waiting_message_says_what_it_goes_with() {
        let talk = works(r#","options""#, [OPUS_AT_MOST, r#"{"id":"mode","value":"acceptEdits","shown":"Accept edits"}"#]);
        let said: Vec<_> = ["w1", "w2"].iter().map(|id| said(&talk.conv.get(id).unwrap().j)).collect();
        assert_eq!(said, [Some("with Opus · Max".to_owned()), Some("with Accept Edits".into())]);
    }
}
