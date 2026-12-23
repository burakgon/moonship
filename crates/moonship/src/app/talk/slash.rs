//! Moonship's own commands in a chat's field: typed after "/", listed with
//! the agent's own, each only where the chat in front can do it. Another
//! part adds a table of its own to `TABLES` (FOR-NEIGHBOURS.md).

use crate::app::{menus::Command, shortcuts};
use crate::chat::js::J;
use crate::letters;

/// What a chat tells of itself, for whether it has a command.
pub struct Facts<'a> {
    /// Its agent, as the chat's hello names it: "claude", "codex", "agy".
    pub agent: &'a str,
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
#[derive(Clone, Copy)]
pub enum Run {
    /// Asked of the chat's program as `{"do":…}`.
    Program(&'static str),
    /// Plan first, or not: the switch beside the field's permissions.
    Plan,
    /// The one picker, at the model's chip.
    Model,
    /// The window does it: `Want::Slash(terminal, name, words after it)`.
    Window,
    /// Done in the chat, with the words after its name: it may ask the
    /// chat's program (`talk.ask`), fill the field (`talk.fill`) or open a
    /// panel over the field (`talk.open_panel`).
    Chat(fn(&mut super::view::Talk, &str)),
}

pub struct Slash {
    pub name: &'static str,
    /// One line of what it does, beside it in the list.
    pub about: &'static str,
    /// What may follow it, in a word or two; "" for nothing: then choosing
    /// it in the list runs it at once.
    pub hint: &'static str,
    /// The agents that have it, as `Facts::agent` names them; none for
    /// every agent.
    pub agents: &'static [&'static str],
    /// Whether the chat in front can do it now; a command it cannot do is
    /// not listed.
    pub offered: fn(&Facts<'_>) -> bool,
    pub run: Run,
}

impl Slash {
    /// Whether the chat in front has it.
    pub fn here(&self, facts: &Facts<'_>) -> bool {
        (self.agents.is_empty() || self.agents.contains(&facts.agent)) && (self.offered)(facts)
    }
}

/// Moonship's commands, in the order the list shows them.
pub const MOONSHIP: &[Slash] = &[
    Slash { name: "/clear", about: "Start this conversation anew", hint: "", agents: &[], offered: |f| f.can("clear"), run: Run::Program("clear") },
    Slash { name: "/compact", about: "Sum the conversation up to free its room", hint: "", agents: &[], offered: |f| f.can("compact"), run: Run::Program("compact") },
    Slash { name: "/plan", about: "Plan first, or stop planning first", hint: "what to plan", agents: &[], offered: |f| plan_choice(f.state).is_some(), run: Run::Plan },
    Slash { name: "/model", about: "Choose the model and its effort", hint: "", agents: &[], offered: |f| f.option("model").is_some_and(|o| !o.flag("locked")), run: Run::Model },
    Slash { name: "/fork", about: "Go on from here in a new tab; this one stays as it is", hint: "", agents: &[], offered: |f| f.can("fork"), run: Run::Window },
    Slash { name: "/btw", about: "Ask on the side, without adding to this conversation", hint: "question", agents: &[], offered: |f| f.can("side"), run: Run::Window },
    Slash { name: "/side", about: "Ask on the side, without adding to this conversation", hint: "question", agents: &[], offered: |f| f.can("side"), run: Run::Window },
    Slash { name: "/drafts", about: if cfg!(target_os = "linux") { "The drafts put aside in this project (Ctrl+S)" } else { "The drafts put aside in this project (⌘S)" }, hint: "", agents: &[], offered: |_| true, run: Run::Chat(|talk, _| talk.show_parked()) },
    Slash { name: "/resume", about: "Find a conversation and go on with it", hint: "", agents: &[], offered: |_| true, run: Run::Window },
];

/// Every part's commands: a part adds its own table here, in one line.
/// The first of a name wins.
pub const TABLES: &[&[Slash]] = &[MOONSHIP, super::panels::PARITY];

/// Every command of Moonship's, in the order the list shows them.
pub fn all() -> impl Iterator<Item = &'static Slash> {
    TABLES.iter().flat_map(|table| table.iter())
}

/// The command of Moonship's that `text` runs, with the words after it:
/// its first word, where the chat in front has it.
pub fn typed<'t>(text: &'t str, facts: &Facts<'_>) -> Option<(&'static Slash, &'t str)> {
    let text = text.trim();
    let (name, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let slash = all().find(|s| s.name == name && s.here(facts))?;
    Some((slash, rest.trim()))
}

/// What the list offers for what was written after "/", in lower case:
/// Moonship's that the chat has, then the agent's own, those that begin so
/// first, then those that have it inside; one name once, Moonship's going
/// first but where it gives way to the agent's own. Each: its name, what it
/// does, what may follow it.
pub fn offered(agents: &[(String, String, String)], facts: &Facts<'_>, typed: &str) -> Vec<(String, String, String)> {
    let mut ours: Vec<(String, String, String)> = vec![];
    let theirs = |s: &Slash| super::panels::gives_way(s, facts) && agents.iter().any(|(name, _, _)| name == s.name);
    for s in all().filter(|s| s.here(facts) && !theirs(s)) {
        if !ours.iter().any(|(name, _, _)| name == s.name) {
            // One is a command of the menus too, and says the keys it has.
            let about = if s.name == "/resume" { shortcuts::hint(s.about, Command::ResumeConversation) } else { s.about.to_owned() };
            ours.push((s.name.to_owned(), about, s.hint.to_owned()));
        }
    }
    let theirs: Vec<(String, String, String)> = agents.iter().filter(|(name, _, _)| !ours.iter().any(|(o, _, _)| o == name)).cloned().collect();
    let all: Vec<(String, String, String)> = ours.into_iter().chain(theirs).collect();
    let begins = |name: &str| letters::begins(name.trim_start_matches('/'), typed);
    let mut found: Vec<&(String, String, String)> = all.iter().filter(|(name, _, _)| begins(name)).collect();
    // What it does is looked in too, for a word of three letters or more.
    let about = |about: &str| typed.chars().count() >= 3 && letters::has(about, typed);
    found.extend(all.iter().filter(|(name, said, _)| !begins(name) && (letters::has(name.trim_start_matches('/'), typed) || about(said))));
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
        let facts = Facts { agent: "claude", state: &state };
        let agents = vec![("/compact".to_owned(), "Claude's own".to_owned(), String::new()), ("/review".to_owned(), "Review a pull request".to_owned(), String::new())];
        let names = |lower: &str| offered(&agents, &facts, lower).into_iter().map(|c| c.0).collect::<Vec<_>>();
        // No fork or side question here; the agent's /compact is Moonship's.
        // The agent's own panels that need no word of `can` (part `parity`).
        assert_eq!(names(""), ["/clear", "/compact", "/plan", "/model", "/drafts", "/resume", "/todos", "/diff", "/review"]);
        assert_eq!(names("c"), ["/clear", "/compact"]);
        // What it does is looked in too, after the names.
        assert_eq!(names("pull"), ["/review"]);
        assert_eq!(typed("/plan add a cache", &facts).map(|(s, rest)| (s.name, rest)), Some(("/plan", "add a cache")));
        assert!(typed("/fork", &facts).is_none());
        assert!(typed("/review", &facts).is_none());
        // A row of another part's, for some agents only.
        let theirs = Slash { name: "/mcp", about: "", hint: "", agents: &["codex"], offered: |_| true, run: Run::Window };
        assert!(!theirs.here(&facts));
        assert!(theirs.here(&Facts { agent: "codex", state: &state }));
    }
}
