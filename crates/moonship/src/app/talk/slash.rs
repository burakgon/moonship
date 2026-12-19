//! Moonship's own commands in a chat's field: typed after "/", listed with
//! the agent's own, each only where the chat in front can do it. Another
//! part adds its command as a row of `MOONSHIP` (FOR-NEIGHBOURS.md).

use crate::chat::js::J;

/// What a chat tells of itself, for whether it has a command.
pub struct Facts<'a> {
    /// The chat's state, whole.
    pub state: &'a J,
}

impl Facts<'_> {
    /// Whether the chat's program says it can do `what` now.
    pub fn can(&self, what: &str) -> bool {
        self.state.arr("can").iter().any(|c| c.as_str() == Some(what))
    }

    pub fn option(&self, id: &str) -> Option<&J> {
        self.state.arr("options").iter().find(|o| o.str("id") == Some(id))
    }
}

/// What a command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Run {
    /// Asked of the chat's program as `{"do":…}`.
    Program(&'static str),
    /// Plan first, or not: the switch beside the field's permissions.
    Plan,
    /// The one picker, at the model's chip.
    Model,
    /// The window does it: `Want::Slash(terminal, name, words after it)`.
    Window,
}

pub struct Slash {
    pub name: &'static str,
    /// One line of what it does, beside it in the list.
    pub about: &'static str,
    /// What may follow it, in a word; "" for nothing.
    pub hint: &'static str,
    pub offered: fn(&Facts<'_>) -> bool,
    pub run: Run,
}

/// Moonship's commands, in the order the list shows them.
pub const MOONSHIP: &[Slash] = &[
    Slash { name: "/clear", about: "Start this conversation anew", hint: "", offered: |f| f.can("clear"), run: Run::Program("clear") },
    Slash { name: "/compact", about: "Sum the conversation up to free its room", hint: "", offered: |f| f.can("compact"), run: Run::Program("compact") },
    Slash { name: "/plan", about: "Plan first, or stop planning first", hint: "what to plan", offered: |f| plan_choice(f.state).is_some(), run: Run::Plan },
    Slash { name: "/model", about: "Choose the model and its effort", hint: "", offered: |f| f.option("model").is_some_and(|o| !o.flag("locked")), run: Run::Model },
    Slash { name: "/fork", about: "Go on from here in a new tab; this one stays as it is", hint: "", offered: |f| f.can("fork"), run: Run::Window },
    Slash { name: "/btw", about: "Ask on the side, without adding to this conversation", hint: "question", offered: |f| f.can("side"), run: Run::Window },
    Slash { name: "/side", about: "Ask on the side, without adding to this conversation", hint: "question", offered: |f| f.can("side"), run: Run::Window },
];

/// The command of Moonship's that `text` runs, with the words after it:
/// its first word, where the chat in front has it.
pub fn typed<'t>(text: &'t str, facts: &Facts<'_>) -> Option<(&'static Slash, &'t str)> {
    let text = text.trim();
    let (name, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let slash = MOONSHIP.iter().find(|s| s.name == name)?;
    (slash.offered)(facts).then_some((slash, rest.trim()))
}

/// What the list offers for what was written after "/", in lower case:
/// Moonship's that the chat has, then the agent's own, those that begin so
/// first, then those that have it inside; one name once, Moonship's going
/// first. Each: its name, what it does, what may follow it.
pub fn offered(agents: &[(String, String, String)], facts: &Facts<'_>, lower: &str) -> Vec<(String, String, String)> {
    let ours = MOONSHIP.iter().filter(|s| (s.offered)(facts)).map(|s| (s.name.to_owned(), s.about.to_owned(), s.hint.to_owned()));
    let theirs = agents.iter().filter(|(name, _, _)| !MOONSHIP.iter().any(|s| s.name == name && (s.offered)(facts))).cloned();
    let all: Vec<(String, String, String)> = ours.chain(theirs).collect();
    let bare = |name: &str| name.trim_start_matches('/').to_lowercase();
    let mut found: Vec<&(String, String, String)> = all.iter().filter(|(name, _, _)| bare(name).starts_with(lower)).collect();
    // What it does is looked in too, for a word of three letters or more.
    let about = |about: &str| lower.chars().count() >= 3 && about.to_lowercase().contains(lower);
    found.extend(all.iter().filter(|(name, said, _)| !bare(name).starts_with(lower) && !lower.is_empty() && (bare(name).contains(lower) || about(said))));
    found.into_iter().cloned().collect()
}

/// The choice of the "mode" option that is planning first, where the
/// agent has one.
pub fn plan_choice(state: &J) -> Option<&J> {
    let mode = state.arr("options").iter().find(|o| o.str("id") == Some("mode"))?;
    mode.arr("choices").iter().find(|c| c.flag("plan") || c.str("id") == Some("plan"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_chat_in_front_can_do_is_listed_and_run() {
        let state = J::parse(r#"{"can":["compact","clear","steer"],"options":[{"id":"model","value":"opus"},{"id":"mode","value":"default","choices":[{"id":"default"},{"id":"plan"}]}]}"#).unwrap();
        let facts = Facts { state: &state };
        let agents = vec![("/compact".to_owned(), "Claude's own".to_owned(), String::new()), ("/review".to_owned(), "Review a pull request".to_owned(), String::new())];
        let names = |lower: &str| offered(&agents, &facts, lower).into_iter().map(|c| c.0).collect::<Vec<_>>();
        // No fork or side question here; the agent's /compact is Moonship's.
        assert_eq!(names(""), ["/clear", "/compact", "/plan", "/model", "/review"]);
        assert_eq!(names("c"), ["/clear", "/compact"]);
        // What it does is looked in too, after the names.
        assert_eq!(names("pull"), ["/review"]);
        assert_eq!(typed("/plan add a cache", &facts).map(|(s, rest)| (s.name, rest)), Some(("/plan", "add a cache")));
        assert!(typed("/fork", &facts).is_none());
        assert!(typed("/review", &facts).is_none());
    }
}
