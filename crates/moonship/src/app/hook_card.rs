//! The question before Moonship changes what an agent reads. Once,
//! unasked, whether to add its hook to Claude Code's settings: the file it
//! would change and the command it would add there, as `moonship hooks
//! install` writes them. And when the user asks for it, whether to set up
//! the agents on this computer: what Moonship adds, for which agents and
//! where, as `moonship skill setup` would; then what it did.
use super::question::{Part, Question, Tone, Words};

const HOOK: Words = Words { card: "hook card", cancel: "decline", accept: "add" };
const HOOK_TOLD: Words = Words { card: "hook card", cancel: "decline", accept: "done" };
const AGENTS: Words = Words { card: "agents card", cancel: "decline", accept: "add" };
const AGENTS_TOLD: Words = Words { card: "agents card", cancel: "decline", accept: "done" };

/// What the card asks, or tells.
enum Says {
    /// Whether to add Claude Code's hook: its settings file and the
    /// command; and why the hook could not be added, once the user asked
    /// and it could not be.
    Hook { file: String, command: &'static str, failed: Option<String> },
    /// Whether to set up the agents.
    Agents,
    /// What setting them up did.
    SetUp,
}

/// The question, asking or telling.
pub struct HookCard {
    says: Says,
    pub question: Question,
}

/// Names as a person lists them: with commas, and "and" before the last.
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl HookCard {
    /// Whether to add `command` to Claude Code's settings `file`.
    pub fn new(file: String, command: &'static str) -> HookCard {
        // The command, broken before its redirections.
        let lines = match command.find(" 2>") {
            Some(at) => vec![command[..at].to_owned(), command[at + 1..].to_owned()],
            None => vec![command.to_owned()],
        };
        let says = "Moonship can add a hook to Claude Code's settings, so that each claude tells it how to resume its conversation:";
        let mut question = Question::new(HOOK, "Bring Claude back after a restart?".into(), vec![(Tone::Plain, says.into())], "Add").declining("Don't Add");
        question.block = std::iter::once(file.clone()).chain(lines).collect();
        question.after = vec![(Tone::Plain, "To take it away later: moonship hooks remove".into())];
        // It comes by itself: Return typed for the Terminal answers nothing.
        question.unasked();
        HookCard { says: Says::Hook { file, command, failed: None }, question }
    }

    /// Whether to set up the `agents` found here: the `files` that would
    /// change, each a hook's or the skill's.
    pub fn agents(agents: &[&str], files: Vec<(bool, String)>) -> HookCard {
        let (hooks, skill) = (files.iter().any(|(hook, _)| *hook), files.iter().any(|(hook, _)| !*hook));
        let them = if agents.len() == 1 { "it" } else { "them" };
        let says = match (agents.is_empty(), hooks, skill) {
            (true, ..) => "No agent was found on this computer. Moonship leaves its skill where Codex, OpenCode and Pi read skills, for one that comes:".to_owned(),
            (false, true, true) => format!("Moonship adds its skill, which tells {them} how to use Moonship from a Terminal, and a hook, which tells each conversation the Terminal it runs in:"),
            (false, true, false) => "Moonship adds a hook, which tells each conversation the Terminal it runs in:".to_owned(),
            (false, false, _) => format!("Moonship adds its skill, which tells {them} how to use Moonship from a Terminal:"),
        };
        let title = if agents.is_empty() { "Set up Moonship's skill?".to_owned() } else { format!("Set up {}?", listed(agents)) };
        let mut question = Question::new(AGENTS, title, vec![(Tone::Plain, says)], "Set Up");
        question.block = files.iter().map(|(hook, file)| format!("{}  {file}", if *hook { "hook " } else { "skill" })).collect();
        let undo = if files.len() == 1 { "To take it away later: moonship skill remove" } else { "To take them away later: moonship skill remove" };
        question.after = vec![(Tone::Plain, undo.into())];
        HookCard { says: Says::Agents, question }
    }

    /// What setting up the agents did: why what could not be done could
    /// not be, and what the user is to know of the rest; `found` unless no
    /// agent was, `hooks` if any of them has a hook.
    pub fn set_up(failed: Vec<String>, notes: Vec<String>, found: bool, hooks: bool) -> HookCard {
        let title = match (failed.is_empty(), found) {
            (false, _) => "Not everything is set up",
            (true, true) => "Your agents are set up",
            (true, false) => "Moonship's skill is set up",
        };
        let wrong = failed.iter().map(|why| (Tone::Failed, capitalized(why)));
        let mut lines: Vec<_> = wrong.chain(notes.into_iter().map(|note| (Tone::Plain, note))).collect();
        let mut after = Vec::new();
        // Nothing to tell: all of it was there.
        if lines.is_empty() {
            let (stands, undo) = match (found, hooks) {
                (false, _) => ("No agent was found on this computer. Moonship's skill is where Codex, OpenCode and Pi read skills, for one that comes.", "To take it away later: moonship skill remove"),
                (true, true) => ("Moonship's skill and hooks are where your agents read them.", "To take them away later: moonship skill remove"),
                (true, false) => ("Moonship's skill is where your agents read it.", "To take it away later: moonship skill remove"),
            };
            lines.push((Tone::Plain, stands.into()));
            after.push((Tone::Plain, undo.into()));
        }
        let mut question = Question::told(AGENTS_TOLD, title.into(), lines, "OK");
        question.after = after;
        HookCard { says: Says::SetUp, question }
    }

    /// Tells why Claude Code's hook could not be added, in place of asking.
    pub fn fail(&mut self, why: String) {
        if let Says::Hook { file, failed, .. } = &mut self.says {
            let mut question = Question::told(HOOK_TOLD, "The hook was not added".into(), vec![(Tone::Plain, "Claude Code's settings are left as they were:".into())], "OK");
            question.block = vec![file.clone()];
            question.after = vec![(Tone::Failed, capitalized(&why))];
            self.question = question;
            *failed = Some(why);
        }
    }

    /// Whether the card asks about Claude Code's hook, and was not told to
    /// add it.
    pub fn unanswered(&self) -> bool {
        matches!(self.says, Says::Hook { failed: None, .. })
    }

    /// Whether the card is about setting up the agents, not Claude Code's
    /// hook alone.
    pub fn of_agents(&self) -> bool {
        !matches!(self.says, Says::Hook { .. })
    }

    /// Whether its answer does what it asks about, not only put it away.
    pub fn does(&self, answer: Part) -> bool {
        answer == Part::Accept && matches!(self.says, Says::Agents | Says::Hook { failed: None, .. })
    }

    /// Where it is, as the hook's or the agents'.
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        self.question.places(size, scale)
    }

    /// What the card tells. Of Claude Code's hook: the file, the command,
    /// and why the hook could not be added, if it could not be. Of the
    /// agents: every line it shows.
    pub fn told(&self, size: (usize, usize), scale: f64) -> String {
        if let Says::Hook { file, command, failed } = &self.says {
            let failed = failed.as_ref().map(|why| format!("\nfailed {why}")).unwrap_or_default();
            return format!("settings {file}\ncommand {command}{failed}");
        }
        self.question.read(size, scale)
    }
}

/// Why something could not be done, from a capital.
fn capitalized(why: &str) -> String {
    why.chars().take(1).flat_map(char::to_uppercase).chain(why.chars().skip(1)).collect()
}
