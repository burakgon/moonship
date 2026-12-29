//! What Claude Code has switches for beside the model and how hard it thinks
//! (0.51): Fast Mode, in which the same model answers sooner and costs more,
//! and Ultracode, Claude's way of working with many agents by itself. Each is
//! a setting of its program that holds for this conversation alone. It says
//! itself which there are: a model is listed with `supportsFastMode`, and
//! `get_settings` tells of the one that answers whether it has Ultracode.

use super::Claude;
use crate::chat::drive::{Driver, Event, fast_mode, switch};
use crate::chat::js::J;

/// The options by their ids, and what Claude Code calls each setting.
const SETTINGS: [(&str, &str); 2] = [("fast", "fastMode"), ("ultracode", "ultracode")];

const NOT_GIVEN: &str = "Fast Mode was not given: Claude answers at its usual speed.";

#[derive(Debug, Default)]
pub struct Switches {
    /// As it was chosen for this conversation.
    fast: Option<bool>,
    ultracode: Option<bool>,
    /// As it is without that: what the person's settings say.
    begins: (bool, bool),
    /// The model that answers has Ultracode.
    has: bool,
    /// How hard the model thinks while nobody chose a level: its own, or the
    /// person's settings', as its program says it (0.54).
    pub(super) level: Option<String>,
    /// Its program writes its summaries ahead, as Moonship had it.
    ahead: bool,
    /// What it was asked for that last.
    asked: String,
    /// How fast the last answer of the turn that runs was, "" where that was
    /// not told; and what Claude Code said as it was not let.
    speed: Option<String>,
    refused: Option<String>,
    /// That Fast Mode was not given was said.
    said: bool,
}

/// What is on or off for a conversation, by the ids of the options: thinking
/// (0.29) and these.
pub const ALL: [&str; 3] = ["thinking", "fast", "ultracode"];

/// Why Fast Mode was not given, as `result` of a turn says it.
fn why_not(result: &J) -> Option<&'static str> {
    match (result.str("fast_mode_state")?, result.str("fast_mode_disabled_reason").unwrap_or_default()) {
        ("cooldown", _) => Some("Fast Mode rests after a limit was reached: Claude answers at its usual speed until then."),
        ("off", "pending") => None,
        ("off", "free") => Some("Fast Mode needs a paid plan of Claude: it answers at its usual speed."),
        ("off", "preference") => Some("Your organization turned Fast Mode off: Claude answers at its usual speed."),
        ("off", "extra_usage_disabled") => Some("Fast Mode needs usage credits, which are off for this account: Claude answers at its usual speed."),
        ("off", "network_error") => Some("Claude Code could not find out whether you have Fast Mode: it answers at its usual speed."),
        ("off", "not_first_party") => Some("The service this Claude Code uses has no Fast Mode: it answers at its usual speed."),
        ("off", "disabled_by_env") => Some("CLAUDE_CODE_DISABLE_FAST_MODE is set: Claude answers at its usual speed."),
        ("off", "model_not_allowed") => Some("This model has no Fast Mode for you: it answers at its usual speed."),
        ("off", _) => Some(NOT_GIVEN),
        _ => None,
    }
}

impl Claude {
    /// The switches the chosen `model` has.
    pub(super) fn switches_of(&self, model: Option<&J>) -> Vec<J> {
        let is = &self.switches;
        let mut options = Vec::new();
        if model.is_some_and(|model| model.flag("supportsFastMode")) {
            options.push(fast_mode(is.fast.unwrap_or(is.begins.0)));
        }
        if is.has {
            options.push(switch("ultracode", "Ultracode", is.ultracode.unwrap_or(is.begins.1), "Ultracode", [("Work with Many Agents", "Claude works with many agents by itself, and uses much more of your plan"), ("Work as Usual", "")]));
        }
        options
    }

    /// What was chosen for this conversation, as the `head` of its journal
    /// has it: its program begins with it.
    pub fn as_chosen(&mut self, head: &J) {
        for id in ALL {
            if let Some(value) = head.get(id).filter(|value| value.as_str().is_some_and(|value| !value.is_empty())) {
                let _ = self.option(id, value);
            }
        }
    }

    /// The person turns the switch `id` on or off; false where it is none.
    pub(super) fn switches(&mut self, id: &str, value: &str, live: bool) -> bool {
        let on = value == "on";
        match id {
            "fast" => {
                self.switches.fast = Some(on);
                (self.switches.said, self.switches.speed, self.switches.refused) = (false, None, None);
            }
            "ultracode" => self.switches.ultracode = Some(on),
            _ => return false,
        }
        if live {
            self.sets(&[(id, on)]);
        }
        true
    }

    fn sets(&mut self, switches: &[(&str, bool)]) {
        let mut settings = J::obj();
        for (id, on) in switches {
            if let Some((_, setting)) = SETTINGS.iter().find(|(of, _)| of == id) {
                settings.set(setting, *on);
            }
        }
        if !settings.members().is_empty() {
            self.control("apply_flag_settings", J::obj().with("settings", settings));
        }
    }

    /// Its program begins, as `initialize` was `answer`ed: what was chosen
    /// before holds for it too.
    pub(super) fn begins_with_switches(&mut self, answer: &J) {
        self.switches.ahead = false;
        self.switches.begins.0 = answer.str("fast_mode_state") == Some("on");
        let chosen: Vec<(&str, bool)> = [("fast", self.switches.fast), ("ultracode", self.switches.ultracode)].into_iter().filter_map(|(id, on)| Some((id, on?))).collect();
        self.sets(&chosen);
        self.asks_for_switches();
    }

    /// Which the model that answers has.
    pub(super) fn asks_for_switches(&mut self) {
        self.control("get_settings", J::obj());
        self.switches.asked = format!("m{}", self.requests);
    }

    /// Has it write its summaries while it works, where its person chose that
    /// here (0.53). `false` in any settings of their own is theirs, and where
    /// those are not told nothing is changed.
    fn prepares_ahead(&mut self, answer: Option<&J>, wanted: bool) {
        const AHEAD: &str = "precomputeCompactionEnabled";
        let says = |settings: Option<&J>, name: &str| settings.and_then(|settings| settings.get(name)).cloned();
        self.compacts_itself = says(answer.and_then(|answer| answer.get("effective")), "autoCompactEnabled") != Some(J::Bool(false));
        let sources = answer.map(|answer| answer.arr("sources")).unwrap_or_default();
        let theirs = sources.iter().filter(|one| one.str("source") != Some("flagSettings"));
        let refused = sources.is_empty() || theirs.clone().any(|one| says(one.get("settings"), AHEAD) == Some(J::Bool(false)));
        if wanted != self.switches.ahead && !(wanted && refused) {
            self.switches.ahead = wanted;
            self.control("apply_flag_settings", J::obj().with("settings", J::obj().with(AHEAD, wanted)));
        }
    }

    /// Whether `response` says that. A Claude Code that knows of none does
    /// not say.
    pub(super) fn heard_of_switches(&mut self, response: &J) -> bool {
        if self.switches.asked.is_empty() || response.str("request_id") != Some(self.switches.asked.as_str()) {
            return false;
        }
        self.switches.asked.clear();
        self.prepares_ahead(response.get("response"), crate::settings::current().chosen.on(crate::settings::Choice::Ahead));
        let applied = response.get("response").and_then(|answer| answer.get("applied")).cloned().unwrap_or_default();
        let (had, was, level) = (self.switches.has, self.switches.begins, self.switches.level.clone());
        if self.effort.is_none() {
            self.switches.level = applied.str("effort").map(str::to_owned);
        }
        self.switches.has = applied.flag("ultracodeAvailable");
        if self.switches.ultracode.is_none() {
            self.switches.begins.1 = applied.flag("ultracode");
        }
        if (had, was, &level) != (self.switches.has, self.switches.begins, &self.switches.level) {
            self.events.push(Event::State(J::obj().with("options", self.options())));
        }
        true
    }

    /// An answer of the conversation's own was as fast as it says; and what
    /// Claude Code says where it was not let.
    pub(super) fn answered_fast(&mut self, message: &J) {
        if message.str("model").is_none_or(|model| model == "<synthetic>") {
            return;
        }
        self.switches.speed = Some(message.get("usage").and_then(|usage| usage.str("speed")).unwrap_or_default().to_owned());
        if self.switches.speed.as_deref() == Some("fast") {
            (self.switches.said, self.switches.refused) = (false, None);
        }
    }

    pub(super) fn told_of_speed(&mut self, notice: &J) {
        if notice.str("key") == Some("fast-mode-overage-rejected") {
            self.switches.refused = notice.str("text").map(str::trim).filter(|words| !words.is_empty()).map(str::to_owned);
        }
    }

    /// The turn that ends with `result` was to answer fast and did not: why
    /// is said, once until it is given again.
    pub(super) fn was_it_fast(&mut self, result: &J) {
        let Some(speed) = self.switches.speed.take().filter(|speed| speed != "fast") else { return };
        if self.switches.fast != Some(true) || self.switches.said {
            return;
        }
        let refused = self.switches.refused.take();
        let Some(why) = refused.or_else(|| why_not(result).or((!speed.is_empty()).then_some(NOT_GIVEN)).map(str::to_owned)) else { return };
        self.switches.said = true;
        self.note("warn", &why, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude() -> Claude {
        let mut claude = Claude::new("0123456789abcdef0123456789abcdef", "/w", "6d9b5079-d021-4612-86e5-6ea0cd1f1b32", None, None, None);
        claude.models = vec![J::parse(r#"{"value":"default","resolvedModel":"claude-opus-5-6","displayName":"Default","supportsFastMode":true}"#).unwrap(), J::parse(r#"{"value":"haiku","resolvedModel":"claude-haiku-5-5","displayName":"Haiku"}"#).unwrap()];
        claude
    }

    /// The switches it offers now, each as it stands.
    fn offered(claude: &Claude) -> Vec<String> {
        claude.options().as_arr().iter().filter(|option| matches!(option.str("id"), Some("fast" | "ultracode"))).map(|option| format!("{} {} {:?}", option.str("id").unwrap(), option.str("value").unwrap(), option.str("shown").unwrap())).collect()
    }

    #[test]
    fn summaries_are_made_ahead_where_nothing_of_the_persons_own_says_no() {
        let answer = |sources: &str, more: &str| J::parse(&format!(r#"{{"effective":{{{more}}},"sources":[{sources}]}}"#)).unwrap();
        let mine = |value: &str| answer(&format!(r#"{{"source":"userSettings","settings":{{{value}}}}}"#), "");
        const ON: &str = r#"{"subtype":"apply_flag_settings","settings":{"precomputeCompactionEnabled":true}}"#;
        let mut one = claude();
        one.prepares_ahead(Some(&mine("")), true);
        one.prepares_ahead(Some(&mine("")), true);
        assert_eq!(asked(&mut one), [ON]);
        one.prepares_ahead(Some(&mine("")), false);
        assert_eq!(asked(&mut one), [ON.replace("true", "false")]);
        for answer in [None, Some(answer("", "")), Some(mine(r#""precomputeCompactionEnabled":false"#))] {
            one.prepares_ahead(answer.as_ref(), true);
            assert!(asked(&mut one).is_empty(), "{answer:?}");
        }
        one.prepares_ahead(Some(&answer("", r#""autoCompactEnabled":false"#)), false);
        assert!(!one.compacts_itself);
    }

    /// What its program was asked for since the last look.
    fn asked(claude: &mut Claude) -> Vec<String> {
        std::mem::take(&mut claude.held).iter().filter_map(|line| J::parse(line)?.get("request").map(J::text)).collect()
    }

    /// It answers what it was asked last, as Claude Code 2.1.358 does in the
    /// real lab.
    fn answers(claude: &mut Claude, applied: &str) {
        let request = claude.requests;
        claude.frame(&format!(r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"m{request}","response":{{"effective":{{}},"sources":[],"applied":{applied}}}}}}}"#));
    }

    #[test]
    fn a_switch_is_there_where_claude_code_has_it_and_what_was_chosen_holds_for_its_next_program() {
        let mut claude = claude();
        assert_eq!(offered(&claude), [r#"fast off """#]);
        claude.begins_with_switches(&J::parse(r#"{"fast_mode_state":"off"}"#).unwrap());
        assert_eq!(asked(&mut claude), [r#"{"subtype":"get_settings"}"#]);
        answers(&mut claude, r#"{"model":"claude-opus-5-6","ultracode":false,"ultracodeAvailable":true}"#);
        assert_eq!(offered(&claude), [r#"fast off """#, r#"ultracode off """#]);
        // Chosen while no program runs: said as the next one begins.
        for id in ["fast", "ultracode"] {
            claude.option(id, &"on".into()).unwrap();
        }
        assert_eq!(asked(&mut claude), [""; 0]);
        assert_eq!(offered(&claude), [r#"fast on "Fast""#, r#"ultracode on "Ultracode""#]);
        claude.begins_with_switches(&J::parse(r#"{"fast_mode_state":"off"}"#).unwrap());
        assert_eq!(asked(&mut claude), [r#"{"subtype":"apply_flag_settings","settings":{"fastMode":true,"ultracode":true}}"#, r#"{"subtype":"get_settings"}"#]);
        // A Claude Code that says nothing of Ultracode has none, and a model
        // that is not said to have Fast Mode is not offered it.
        answers(&mut claude, r#"{"model":"claude-haiku-5-5"}"#);
        claude.model = Some("haiku".into());
        assert_eq!(offered(&claude), [""; 0]);
        // The person's settings have it on.
        let mut theirs = self::claude();
        theirs.begins_with_switches(&J::parse(r#"{"fast_mode_state":"on"}"#).unwrap());
        answers(&mut theirs, r#"{"ultracode":true,"ultracodeAvailable":true}"#);
        assert_eq!(offered(&theirs), [r#"fast on "Fast""#, r#"ultracode on "Ultracode""#]);
        // As it was chosen for the conversation, when it is opened again.
        let mut again = self::claude();
        again.as_chosen(&J::parse(r#"{"model":"opus","thinking":"off","fast":"on"}"#).unwrap());
        assert_eq!((again.parity.thinking, again.switches.fast, again.switches.ultracode), (Some(false), Some(true), None));
    }

    #[test]
    fn while_nobody_chose_a_level_the_one_that_its_program_works_at_is_told() {
        let mut claude = claude();
        claude.models[0].set("supportedEffortLevels", J::parse(r#"["low","medium","max"]"#).unwrap());
        let effort = |claude: &Claude| {
            let option = claude.options().as_arr().iter().find(|option| option.str("id") == Some("effort")).cloned().unwrap();
            ["value", "shown", "own"].map(|key| option.str(key).unwrap_or("none").to_owned())
        };
        claude.begins_with_switches(&J::obj());
        assert_eq!(effort(&claude), ["", "", "none"]);
        answers(&mut claude, r#"{"model":"claude-opus-5-6","effort":"medium"}"#);
        assert_eq!(effort(&claude), ["", "Medium", "medium"]);
        // Another is chosen: which one was the model's own stays known.
        claude.option("effort", &"max".into()).unwrap();
        claude.asks_for_switches();
        answers(&mut claude, r#"{"model":"claude-opus-5-6","effort":"max"}"#);
        assert_eq!(effort(&claude), ["max", "Max", "medium"]);
        // Of another model nothing is known yet.
        claude.option("model", &"default".into()).unwrap();
        assert_eq!(effort(&claude), ["max", "Max", "none"]);
    }

    #[test]
    fn fast_mode_that_was_asked_for_and_not_given_says_why_and_says_it_once() {
        let mut claude = claude();
        let turn = |claude: &mut Claude, speed: &str, result: &str| {
            claude.working = true;
            claude.ours = vec!["u1".into()];
            claude.frame(&format!(r#"{{"type":"assistant","message":{{"id":"m1","model":"claude-opus-5-6","content":[{{"type":"text","text":"Done."}}],"usage":{{"output_tokens":1{speed}}}}},"parent_tool_use_id":null}}"#));
            claude.frame(&format!(r#"{{"type":"result","subtype":"success","is_error":false,"user_message_uuids":["u1"]{result}}}"#));
            let notes = claude.events().into_iter().filter_map(|event| match event {
                Event::Set(item) if item.str("kind") == Some("note") => item.str("text").map(str::to_owned),
                _ => None,
            });
            notes.collect::<Vec<String>>()
        };
        let off = |why: &str| format!(r#","fast_mode_state":"off","fast_mode_disabled_reason":"{why}""#);
        let standard = r#","speed":"standard""#;
        assert_eq!(turn(&mut claude, standard, &off("free")), [""; 0], "nobody asked for it");
        claude.option("fast", &"on".into()).unwrap();
        assert_eq!(turn(&mut claude, "", &off("free")), ["Fast Mode needs a paid plan of Claude: it answers at its usual speed."]);
        assert_eq!(turn(&mut claude, "", &off("free")), [""; 0]);
        // Given, and then not any more.
        assert_eq!(turn(&mut claude, r#","speed":"fast""#, r#","fast_mode_state":"on""#), [""; 0]);
        assert_eq!(turn(&mut claude, standard, r#","fast_mode_state":"cooldown""#), ["Fast Mode rests after a limit was reached: Claude answers at its usual speed until then."]);
        // Switched on again: what Claude Code itself said of it comes first.
        claude.option("fast", &"on".into()).unwrap();
        claude.frame(r#"{"type":"system","subtype":"notification","key":"fast-mode-overage-rejected","text":"Fast mode disabled · extra usage credits exhausted"}"#);
        assert_eq!(turn(&mut claude, standard, r#","fast_mode_state":"off""#), ["Fast mode disabled · extra usage credits exhausted"]);
        // Not told how fast it was, with nothing that says it is off.
        claude.option("fast", &"on".into()).unwrap();
        assert_eq!(turn(&mut claude, "", r#","fast_mode_state":"on""#), [""; 0]);
        assert_eq!(turn(&mut claude, standard, r#","fast_mode_state":"on""#), ["Fast Mode was not given: Claude answers at its usual speed."]);
    }
}
