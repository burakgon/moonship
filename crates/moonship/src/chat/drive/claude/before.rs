//! What a chat with Claude Code offers before its program runs (0.55): opened
//! again, taken up from a Terminal or found again, that begins with the next
//! message alone, with the model, the effort and the mode chosen till then. Its
//! models are those that it told last for this account. Where that is long ago,
//! or never was, it is asked for them once somebody looks at the chat.

use super::{Claude, answered_in, claude_env, own_folder, told_mode, transcript};
use crate::agents::Agent;
use crate::chat::drive::{Event, offers};
use crate::chat::js::J;
use std::path::{Path, PathBuf};

/// Why the model is not chosen yet, and why it cannot be.
const ASKS: &str = "Asking Claude Code for its models…";
const UNTOLD: &str = "Claude Code tells its models once it runs: send a message.";

#[derive(Debug, Default)]
pub(super) struct Before {
    /// What is offered is of before its program: that has not said it yet.
    pub(super) on: bool,
    asks: offers::Asks,
    /// The mode the person's own settings have it begin in.
    pub(super) mode: Option<String>,
}

/// Of what the person's own settings of Claude Code say for a conversation in
/// `folder`: the mode it begins in, and how hard it thinks. Those of a project
/// let it do nothing by itself that the person's do not.
fn settled(folder: &Path, home: Option<&Path>) -> [Option<String>; 2] {
    let read = |file: PathBuf| std::fs::read_to_string(file).ok().and_then(|text| J::parse(&text));
    let project = folder.join(".claude");
    let projects = ["settings.local.json", "settings.json"].map(|name| read(project.join(name)));
    let own = home.and_then(|home| read(home.join("settings.json")));
    let mode = |settings: &J| settings.get("permissions")?.str("defaultMode").map(told_mode);
    let narrow = |mode: &String| matches!(mode.as_str(), "default" | "acceptEdits" | "plan" | "dontAsk");
    let level = |settings: &J| settings.str("effortLevel").map(str::to_owned);
    [
        projects.iter().flatten().find_map(|settings| mode(settings).filter(narrow)).or_else(|| own.as_ref().and_then(mode)),
        projects.iter().flatten().chain(&own).find_map(level),
    ]
}

/// Where the person's own settings are: a test reads none of theirs.
fn home() -> Option<PathBuf> {
    if cfg!(test) { None } else { own_folder() }
}

impl Claude {
    /// Opened again, or taken up, its program begins with the next message
    /// only: what it can is the same in every chat, and what there is to
    /// choose is as it was told last.
    pub fn opened(&mut self) {
        self.before.on = true;
        if let Some((told, young)) = offers::had(Agent::Claude) {
            self.models = told.arr("models").to_vec();
            if young && !self.models.is_empty() {
                self.before.asks.need_not();
            }
        }
        // It goes on with the model that answered in it, where no other was
        // chosen.
        if self.model.is_none() && self.answering.is_none() {
            let [model, _] = transcript(&self.session).map(|record| answered_in(&record)).unwrap_or_default();
            self.answering = model;
        }
        let [mode, level] = settled(Path::new(&self.folder), home().as_deref());
        self.before.mode = mode;
        if self.effort.is_none() {
            self.switches.level = level;
        }
        self.events.push(Event::State(J::obj().with("can", Self::can()).with("options", self.options())));
    }

    /// Somebody looks: models that are none, or of long ago, are asked for.
    pub(super) fn asks_before(&mut self) {
        if !self.before.on || self.process.is_some() {
            return;
        }
        let Some(program) = crate::profiles::program(Agent::Claude) else { return self.before.asks.need_not() };
        let Ok(home) = claude_env("CLAUDE_CONFIG_DIR") else { return self.before.asks.need_not() };
        self.before.asks.ask(move || crate::models::of_claude(Some(&program), home.as_deref()));
    }

    pub(super) fn before_wake(&self) -> Option<std::time::Instant> {
        self.before.asks.wake()
    }

    pub(super) fn before_tick(&mut self) {
        let Some(models) = self.before.asks.told() else { return };
        if !self.before.on {
            return;
        }
        if !models.is_empty() {
            offers::says(Agent::Claude, J::obj().with("models", J::Arr(models.clone())));
            self.models = models;
        }
        self.events.push(Event::State(J::obj().with("options", self.options())));
    }

    /// Its program told its models: they hold, and are kept for the next chat.
    pub(super) fn tells_its_models(&mut self) {
        (self.before.on, self.before.mode) = (false, None);
        self.before.asks.need_not();
        let models = crate::models::kept_of_claude(&self.models);
        if !models.is_empty() {
            offers::says(Agent::Claude, J::obj().with("models", J::Arr(models)));
        }
    }

    /// Why no model can be chosen now: none where one can.
    pub(super) fn no_models(&self) -> Option<&'static str> {
        (self.before.on && self.models.is_empty()).then(|| if self.before.asks.may_tell() { ASKS } else { UNTOLD })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::drive::Driver;

    const ROWS: &str = r#"[{"value":"default","resolvedModel":"claude-opus-5-6","displayName":"Default (recommended)","description":"Opus 5.6 · Best for complex work","supportedEffortLevels":["low","high","max"],"supportsFastMode":true},{"value":"sonnet","resolvedModel":"claude-sonnet-5-6","displayName":"Sonnet","supportedEffortLevels":["low","high"]}]"#;

    fn claude(model: Option<&str>, effort: Option<&str>) -> Claude {
        let mut claude = Claude::new("0123456789abcdef0123456789abcdef", "/w/orbit", "6d9b5079-d021-4612-86e5-6ea0cd1f1b32", model.map(str::to_owned), effort.map(str::to_owned), None);
        // The Terminal of whoever runs this may go through a profile.
        claude.begins = None;
        claude
    }

    /// What it offers now: each option as its value and what is shown of it.
    fn offered(claude: &mut Claude) -> Vec<String> {
        let told = claude.events().into_iter().rev().find_map(|event| match event {
            Event::State(state) => state.get("options").cloned(),
            _ => None,
        });
        told.unwrap_or_default().as_arr().iter().map(|option| format!("{} {} {:?}{}", option.str("id").unwrap(), option.str("value").unwrap(), option.str("shown").unwrap(), if option.flag("locked") { " locked" } else { "" })).collect()
    }

    #[test]
    fn a_chat_offers_its_choices_before_its_program_runs() {
        offers::tests::kept_for("claude-before");
        // Nothing was ever told: the model it has is named, and is to be
        // chosen once Claude Code told which there are.
        let mut first = claude(Some("claude-opus-5-6"), Some("max"));
        first.opened();
        assert_eq!(offered(&mut first), [r#"model claude-opus-5-6 "Opus 5.6" locked"#, r#"effort max "Max" locked"#, r#"mode default "Ask Before Edits""#, r#"thinking on """#]);
        assert_eq!(first.options().as_arr()[0].str("why"), Some(ASKS));
        first.before.asks.ask(|| J::parse(ROWS).unwrap().as_arr().to_vec());
        while first.before.asks.runs() {
            first.before_tick();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        const ALL: [&str; 5] = [r#"model default "Opus 5.6""#, r#"effort max "Max""#, r#"mode default "Ask Before Edits""#, r#"thinking on """#, r#"fast off """#];
        assert_eq!(offered(&mut first), ALL);
        // The next chat offers them as it is opened, and takes a choice.
        let mut next = claude(Some("claude-opus-5-6"), Some("max"));
        next.opened();
        assert_eq!(offered(&mut next), ALL);
        next.option("model", &"sonnet".into()).unwrap();
        next.option("effort", &"high".into()).unwrap();
        next.option("mode", &"plan".into()).unwrap();
        assert_eq!(offered(&mut next), [r#"model sonnet "Sonnet 5.6""#, r#"effort high "High""#, r#"mode plan "Plan First""#, r#"thinking on """#]);
        assert!(next.process.is_none());
    }

    #[test]
    fn where_claude_code_tells_no_models_the_rest_is_still_to_choose() {
        let mut claude = claude(None, None);
        claude.opened();
        claude.before.asks.ask(Vec::new);
        while claude.before.asks.runs() {
            claude.before_tick();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let options = claude.options();
        assert_eq!(options.as_arr()[0].str("why"), Some(UNTOLD));
        assert!(options.as_arr().iter().any(|option| option.str("id") == Some("mode") && !option.flag("locked")));
    }

    #[test]
    fn the_persons_own_settings_say_how_it_begins() {
        let folder = std::env::temp_dir().join(format!("moonship-settled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (home, project) = (folder.join("home"), folder.join("orbit/.claude"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        let says = |file: PathBuf, text: &str| std::fs::write(file, text).unwrap();
        let settled = || settled(&folder.join("orbit"), Some(&home)).map(Option::unwrap_or_default);
        assert_eq!(settled(), ["", ""]);
        says(home.join("settings.json"), r#"{"permissions":{"defaultMode":"bypassPermissions"},"effortLevel":"high"}"#);
        assert_eq!(settled(), ["bypassPermissions", "high"]);
        // A project makes it narrower, never wider.
        says(project.join("settings.json"), r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#);
        assert_eq!(settled()[0], "bypassPermissions");
        says(home.join("settings.json"), r#"{"permissions":{"defaultMode":"manual"}}"#);
        assert_eq!(settled(), ["default", ""]);
        says(project.join("settings.local.json"), r#"{"permissions":{"defaultMode":"acceptEdits"},"effortLevel":"low"}"#);
        assert_eq!(settled(), ["acceptEdits", "low"]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
