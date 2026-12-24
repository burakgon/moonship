//! The question before Moonship changes what an agent reads. Once,
//! unasked, whether to add its hook to Claude Code's settings: the file it
//! would change and the command it would add there, as `moonship hooks
//! install` writes them; and once whether to have Claude Code load
//! Moonship's mod, with the folder it is put in. And when the user asks for
//! it, whether to set up the agents on this computer: what Moonship adds,
//! for which agents and where, as `moonship skill setup` would; then what
//! it did.
use super::question::{Part, Question, Tone, Words};
use crate::agents::Part as Item;

const HOOK: Words = Words { card: "hook card", cancel: "decline", accept: "add" };
const HOOK_TOLD: Words = Words { card: "hook card", cancel: "decline", accept: "done" };
const AGENTS: Words = Words { card: "agents card", cancel: "decline", accept: "add" };
const AGENTS_TOLD: Words = Words { card: "agents card", cancel: "decline", accept: "done" };

/// What the card asks, or tells.
enum Says {
    /// Whether to add Claude Code's hook, by its settings file and the
    /// command, and the mod, by its folder, or one of the two; and why what
    /// could not be added could not be, once the user asked for it.
    Claude { hook: Option<(String, &'static str)>, folder: Option<String>, failed: Vec<String> },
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

/// What the mod is for, wherever a card names it.
const MOD: &str = "the chat of a claude in a Terminal goes back without typing there and shows what fills its context";

impl HookCard {
    /// Whether to add the command of `hook` to Claude Code's settings, by
    /// their file, and Moonship's mod to what it loads, from `folder`.
    pub fn new(hook: Option<(String, &'static str)>, folder: Option<String>) -> HookCard {
        // The command, broken before its redirections.
        let lines = |command: &str| match command.find(" 2>") {
            Some(at) => vec![command[..at].to_owned(), command[at + 1..].to_owned()],
            None => vec![command.to_owned()],
        };
        let where_it_runs = "The mod runs in Moonship's Terminals alone, in those opened from now on. Claude Code lists it under /plugin.";
        let (title, says, block, after) = match (&hook, &folder) {
            (Some((file, command)), None) => (
                "Bring Claude back after a restart?",
                "Moonship can add a hook to Claude Code's settings, so that each claude tells it how to resume its conversation:".to_owned(),
                std::iter::once(file.clone()).chain(lines(command)).collect(),
                vec!["To take it away later: moonship hooks remove"],
            ),
            (Some((file, command)), Some(folder)) => (
                "Set up Claude Code?",
                format!("Moonship can add a hook to its settings, so that each claude tells it how to resume its conversation after a restart, and a mod, with which {MOD}:"),
                [format!("hook  {file}")].into_iter().chain(lines(command).into_iter().map(|line| format!("      {line}"))).chain([format!("mod   {folder}")]).collect(),
                vec![where_it_runs, "To take them away later: moonship skill remove"],
            ),
            (None, folder) => ("Add Moonship's mod to Claude Code?", format!("With it {MOD}:"), folder.iter().cloned().collect(), vec![where_it_runs, "To take it away later: moonship skill remove"]),
        };
        // Both of them are what setting an agent up is; one of them is added.
        let (go, not) = if hook.is_some() && folder.is_some() { ("Set Up", "Don’t Set Up") } else { ("Add", "Don’t Add") };
        let mut question = Question::new(HOOK, title.into(), vec![(Tone::Plain, says)], go).declining(not);
        question.block = block;
        question.after = after.into_iter().map(|line| (Tone::Plain, line.to_owned())).collect();
        // It comes by itself: Return typed for the Terminal answers nothing.
        question.unasked();
        HookCard { says: Says::Claude { hook, folder, failed: Vec::new() }, question }
    }

    /// Whether to set up the `agents` found here: the `files` that would
    /// change, each the skill, a hook's, the folder of Claude Code's mod or
    /// Pi's extension.
    pub fn agents(agents: &[&str], files: Vec<(Item, String)>) -> HookCard {
        let them = if agents.len() == 1 { "it" } else { "them" };
        let says = if agents.is_empty() {
            "No agent was found on this computer. Moonship leaves its skill where Codex, OpenCode and Pi read skills, for one that comes:".to_owned()
        } else {
            let adds: Vec<_> = [Item::Skill, Item::Hook, Item::Mod, Item::Extension]
                .into_iter()
                .filter(|item| files.iter().any(|(of, _)| of == item))
                .map(|item| match item {
                    Item::Skill => format!("its skill, which tells {them} how to use Moonship from a Terminal"),
                    Item::Hook => "a hook, which tells each conversation the Terminal it runs in".to_owned(),
                    Item::Mod => format!("a mod for Claude Code, with which {MOD}"),
                    Item::Extension => "an extension for Pi, with which its chat goes back in a conversation".to_owned(),
                })
                .collect();
            match adds.as_slice() {
                [rest @ .., last] if !rest.is_empty() => format!("Moonship adds {}, and {last}:", rest.join(", ")),
                adds => format!("Moonship adds {}:", adds.concat()),
            }
        };
        let title = if agents.is_empty() { "Set up Moonship's skill?".to_owned() } else { format!("Set up {}?", listed(agents)) };
        let mut question = Question::new(AGENTS, title, vec![(Tone::Plain, says)], "Set Up");
        let wide = files.iter().map(|(item, _)| item.word().len()).max().unwrap_or_default().max(Item::Skill.word().len());
        question.block = files.iter().map(|(item, file)| format!("{:wide$}  {file}", item.word())).collect();
        let undo = if files.len() == 1 { "To take it away later: moonship skill remove" } else { "To take them away later: moonship skill remove" };
        question.after = vec![(Tone::Plain, undo.into())];
        HookCard { says: Says::Agents, question }
    }

    /// What setting up the agents did: why what could not be done could
    /// not be, and what the user is to know of the rest; `found` unless no
    /// agent was, and what there is beside the skill for them.
    pub fn set_up(failed: Vec<String>, notes: Vec<String>, found: bool, beside: &[Item]) -> HookCard {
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
            let names = [(Item::Hook, "hooks"), (Item::Mod, "mod"), (Item::Extension, "extension")].into_iter().filter(|(item, _)| beside.contains(item)).map(|(_, name)| name);
            let names: Vec<_> = std::iter::once("skill").chain(names).collect();
            let (stands, undo) = match (found, names.len()) {
                (false, _) => ("No agent was found on this computer. Moonship's skill is where Codex, OpenCode and Pi read skills, for one that comes.".to_owned(), "To take it away later: moonship skill remove"),
                (true, 1) => ("Moonship's skill is where your agents read it.".to_owned(), "To take it away later: moonship skill remove"),
                (true, _) => (format!("Moonship's {} are where your agents read them.", listed(&names)), "To take them away later: moonship skill remove"),
            };
            lines.push((Tone::Plain, stands));
            after.push((Tone::Plain, undo.into()));
        }
        let mut question = Question::told(AGENTS_TOLD, title.into(), lines, "OK");
        question.after = after;
        HookCard { says: Says::SetUp, question }
    }

    /// Whether it asks about Claude Code's hook, and about the mod.
    pub fn asks(&self) -> (bool, bool) {
        match &self.says {
            Says::Claude { hook, folder, failed } if failed.is_empty() => (hook.is_some(), folder.is_some()),
            _ => (false, false),
        }
    }

    /// Tells why Claude Code's hook, or the mod, could not be added, in place
    /// of asking: what is not told of was.
    pub fn fail(&mut self, hook_failed: Option<String>, mod_failed: Option<String>) {
        let Says::Claude { hook, folder, failed } = &mut self.says else { return };
        let (title, left) = match (&hook_failed, &mod_failed) {
            (Some(_), None) => ("The hook was not added", "Claude Code's settings are left as they were:"),
            (None, _) => ("The mod was not added", "Moonship cannot write its folder:"),
            _ => ("The hook and the mod were not added", "Claude Code's settings are left as they were, and Moonship cannot write the mod's folder:"),
        };
        let mut question = Question::told(HOOK_TOLD, title.into(), vec![(Tone::Plain, left.into())], "OK");
        let file = hook.as_ref().map(|(file, _)| file).filter(|_| hook_failed.is_some());
        question.block = file.into_iter().chain(folder.as_ref().filter(|_| mod_failed.is_some())).cloned().collect();
        *failed = hook_failed.into_iter().chain(mod_failed).collect();
        question.after = failed.iter().map(|why| (Tone::Failed, capitalized(why))).collect();
        self.question = question;
    }

    /// Whether the card is about setting up the agents, not Claude Code's
    /// hook and mod alone.
    pub fn of_agents(&self) -> bool {
        !matches!(self.says, Says::Claude { .. })
    }

    /// Whether its answer does what it asks about, not only put it away.
    pub fn does(&self, answer: Part) -> bool {
        answer == Part::Accept && (matches!(self.says, Says::Agents) || self.asks() != (false, false))
    }

    /// Where it is, as the hook's or the agents'.
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        self.question.places(size, scale)
    }

    /// What the card tells. Of Claude Code: the hook's file and command, the
    /// mod's folder, and why what could not be added could not be. Of the
    /// agents: every line it shows.
    pub fn told(&self, size: (usize, usize), scale: f64) -> String {
        let Says::Claude { hook, folder, failed } = &self.says else { return self.question.read(size, scale) };
        let hook = hook.iter().map(|(file, command)| format!("settings {file}\ncommand {command}"));
        hook.chain(folder.iter().map(|folder| format!("mod {folder}"))).chain(failed.iter().map(|why| format!("failed {why}"))).collect::<Vec<_>>().join("\n")
    }
}

/// Why something could not be done, from a capital.
fn capitalized(why: &str) -> String {
    why.chars().take(1).flat_map(char::to_uppercase).chain(why.chars().skip(1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent is set up in the same words whoever asks for it; a card for
    /// one thing alone says that it is added.
    #[test]
    fn claude_code_is_set_up_in_the_words_of_every_agent() {
        let hook = || Some(("~/.claude/settings.json".to_owned(), "moonship hook claude"));
        let folder = || Some("~/.local/share/moonship/mod".to_owned());
        let buttons = |card: HookCard| card.question.read((1200, 900), 1.).lines().filter_map(|line| line.strip_prefix("button ").map(str::to_owned)).collect::<Vec<_>>();
        assert_eq!(buttons(HookCard::agents(&["Pi"], vec![]))[0], "Set Up");
        assert_eq!(buttons(HookCard::new(hook(), folder())), ["Set Up", "Don’t Set Up"]);
        for one in [HookCard::new(hook(), None), HookCard::new(None, folder())] {
            assert_eq!(buttons(one), ["Add", "Don’t Add"]);
        }
    }
}
