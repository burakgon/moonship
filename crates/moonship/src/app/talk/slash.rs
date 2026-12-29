//! Moonship's own commands in a chat's field: typed after "/", listed with
//! the agent's own, each only where the chat in front can do it. Another
//! part adds a table of its own to `TABLES` (FOR-NEIGHBOURS.md).

use super::menu::{Does, Row};
use super::nearest::{self, ABOUT, NAME};
use crate::agents::OFFERED;
use crate::app::{menus::Command, shortcuts};
use crate::chat::js::J;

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

/// One of the agent's own commands, or a skill it was given, as the chat's
/// program tells it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Told {
    pub name: String,
    pub about: String,
    /// The same in a few words, where it has some of its own for a list.
    pub short: String,
    pub hint: String,
    /// Where it is from: "agent", "project", "you" or "plugin" with its name;
    /// nothing from a program before 0.51.
    pub from: String,
    /// The file that says what it does.
    pub file: Option<String>,
}

impl Told {
    pub fn of(c: &J) -> Option<Told> {
        let words = |key: &str| c.str(key).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        Some(Told { name: c.str("name")?.to_owned(), about: words("about"), short: words("short"), hint: words("hint"), from: words("from"), file: c.str("path").filter(|path| path.starts_with('/')).map(str::to_owned) })
    }

    /// Whether it was given to the agent by a file: such a one it is told of
    /// anywhere in a message by its name.
    fn given(&self) -> bool {
        matches!(self.from.as_str(), "project" | "you") || self.from.starts_with("plugin")
    }

    /// Whose it is, as its row says it.
    fn whose(&self, facts: &Facts<'_>) -> String {
        match self.from.as_str() {
            "project" => "Project".to_owned(),
            "you" => "Yours".to_owned(),
            "agent" => OFFERED.into_iter().find(|known| known.chat_name() == facts.agent).map_or(String::new(), |known| known.title().to_owned()),
            from => from.strip_prefix("plugin").map_or(String::new(), |name| name.trim().to_owned()),
        }
    }

    fn row(&self, facts: &Facts<'_>) -> Row {
        // One that takes nothing after it goes as it is chosen.
        let (puts, does) = if self.hint.is_empty() { (self.name.clone(), Does::Send) } else { (format!("{} ", self.name), Does::Write) };
        let (aside, whole) = if self.short.is_empty() || self.short == self.about { (self.about.clone(), String::new()) } else { (self.short.clone(), self.about.clone()) };
        Row { name: self.name.clone(), hint: self.hint.clone(), aside, whole, from: self.whose(facts), file: self.file.clone(), puts, does, ..Row::default() }
    }
}

/// The commands that are done within a message, their word taken out of it:
/// none that ends or clears something.
const WITHIN: [&str; 2] = ["/model", "/plan"];

/// Those of a list that have what was `typed`, in what it does too where
/// `about`, the nearest first and of those as near the ones that stand first;
/// all of them where nothing was. What it does, and letters that only stand
/// in order, are looked in from three letters on.
fn nearest(rows: Vec<Row>, typed: &str, about: bool) -> Vec<Row> {
    if typed.is_empty() {
        return rows;
    }
    let long = typed.chars().count() >= 3;
    let name = nearest::Counts { inside: NAME.inside.filter(|_| about), in_order: NAME.in_order.filter(|_| about && long), ..NAME };
    let mut found: Vec<(u32, Row)> = rows
        .into_iter()
        .filter_map(|row| {
            let of_name = nearest::score(row.name.trim_start_matches(['/', ':']), typed, &name);
            let of_about = if about && long { [row.aside.as_str(), row.whole.as_str()].into_iter().filter_map(|words| nearest::score(words, typed, &ABOUT)).min() } else { None };
            Some((of_name.into_iter().chain(of_about).min()?, row))
        })
        .collect();
    found.sort_by_key(|(score, _)| *score);
    found.into_iter().map(|(_, row)| row).collect()
}

/// Moonship's that the chat has, each name once, but for those that give way
/// to the agent's own.
fn ours(agents: &[Told], facts: &Facts<'_>) -> Vec<Row> {
    let mut rows: Vec<Row> = vec![];
    let theirs = |s: &Slash| super::panels::gives_way(s, facts) && agents.iter().any(|told| told.name == s.name);
    // Whose each is, is said of all or of none.
    let from = if agents.iter().any(|told| !told.from.is_empty()) { "Moonship" } else { "" };
    for s in all().filter(|s| s.here(facts) && !theirs(s)) {
        if !rows.iter().any(|row| row.name == s.name) {
            // One is a command of the menus too, and says the keys it has.
            let about = if s.name == "/resume" { shortcuts::hint(s.about, Command::ResumeConversation) } else { s.about.to_owned() };
            rows.push(Row { from: from.to_owned(), ..Told { name: s.name.to_owned(), about, hint: s.hint.to_owned(), ..Told::default() }.row(facts) });
        }
    }
    rows
}

/// What the list offers for what was written after the "/" that begins a
/// message: Moonship's that the chat has, then the agent's own, then what it
/// was given by files, the nearest to that first. One name stands once,
/// Moonship's going first but where it gives way to the agent's own.
pub fn offered(agents: &[Told], facts: &Facts<'_>, typed: &str) -> Vec<Row> {
    let mut rows = ours(agents, facts);
    let known: Vec<String> = rows.iter().map(|row| row.name.clone()).collect();
    let theirs = agents.iter().filter(|told| !known.contains(&told.name));
    let (given, own): (Vec<&Told>, Vec<&Told>) = theirs.partition(|told| told.given());
    rows.extend(own.into_iter().chain(given).map(|told| told.row(facts)));
    nearest(rows, typed, true)
}

/// What it offers for a "/" within a message: what the agent was given by
/// files, written there by its name, and the two of Moonship's that are done
/// at once and leave the message as it is.
pub fn within(agents: &[Told], facts: &Facts<'_>, typed: &str) -> Vec<Row> {
    let given = agents.iter().filter(|told| told.given()).map(|told| Row { puts: format!("{} ", told.name), does: Does::Write, ..told.row(facts) });
    let done = ours(agents, facts).into_iter().filter_map(|row| Some(Row { hint: String::new(), puts: String::new(), does: Does::Run(WITHIN.into_iter().find(|name| *name == row.name)?), ..row }));
    nearest(given.chain(done).collect(), typed, false)
}

/// What it offers for a ":" that begins a word: the skills and commands that
/// a file gives, whose words come into the field in its place.
pub fn skills(agents: &[Told], facts: &Facts<'_>, typed: &str) -> Vec<Row> {
    let rows = agents.iter().filter(|told| told.given() && told.file.is_some()).map(|told| Row { hint: String::new(), puts: String::new(), does: Does::Say, name: format!(":{}", told.name.trim_start_matches(['/', '$'])), ..told.row(facts) });
    nearest(rows.collect(), typed, true)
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

    fn told(line: &str) -> Told {
        Told::of(&J::parse(line).unwrap()).unwrap()
    }

    /// The nearest is first: the same name, one that begins so, a part of
    /// one that does, then what has it inside, then what says it of itself.
    /// Among those as near Moonship's go before the agent's and those before
    /// what it was given; with nothing typed all of them stand so.
    #[test]
    fn all_that_fits_is_listed_and_the_nearest_first() {
        let state = J::parse(r#"{"can":["clear"]}"#).unwrap();
        let facts = Facts { agent: "claude", state: &state };
        let agents = [
            told(r#"{"name":"/tidy","about":"Clear what is done with","from":"you","path":"/home/ada/.claude/commands/tidy.md"}"#),
            told(r#"{"name":"/code-review","about":"Review the change","from":"plugin orbit"}"#),
            told(r#"{"name":"/review","about":"Review a pull request","hint":"[number]","from":"agent"}"#),
            told(r#"{"name":"/preview","about":"Show it","from":"project","path":"skills/preview/SKILL.md"}"#),
            told(r#"{"name":"/init","about":"Write a CLAUDE.md","from":"agent"}"#),
        ];
        let rows = |typed: &str| offered(&agents, &facts, typed);
        let names = |typed: &str| rows(typed).into_iter().map(|row| row.name).collect::<Vec<_>>();
        assert_eq!(names(""), ["/clear", "/drafts", "/resume", "/todos", "/diff", "/review", "/init", "/tidy", "/code-review", "/preview"]);
        assert_eq!(names("review"), ["/review", "/code-review", "/preview"]);
        assert_eq!(names("rev"), ["/review", "/code-review", "/preview"]);
        assert_eq!(names("clear"), ["/clear", "/tidy"]);
        assert_eq!(names("cdrv"), ["/code-review"]);
        assert_eq!(names("REVİEW"), ["/review", "/code-review", "/preview"]);
        let whose: Vec<_> = rows("").into_iter().map(|row| (row.name, row.from)).filter(|(name, _)| ["/clear", "/review", "/tidy", "/code-review", "/preview"].contains(&name.as_str())).map(|(_, from)| from).collect();
        assert_eq!(whose, ["Moonship", "Claude Code", "Yours", "orbit", "Project"]);
        // Only a whole path is a file that can be opened.
        assert_eq!((rows("tidy")[0].file.as_deref(), rows("preview")[0].file.as_deref()), (Some("/home/ada/.claude/commands/tidy.md"), None));
        // What it says of itself in few words is beside it, all of it is
        // said of the lit one, and both are looked in.
        let short = [told(r#"{"name":"/review","about":"Review the current diff, or a pull request by its number","short":"Review a change","from":"agent"}"#)];
        let row = &offered(&short, &facts, "number")[0];
        assert_eq!((row.aside.as_str(), row.says()), ("Review a change", "Review the current diff, or a pull request by its number"));
        assert_eq!(rows("preview")[0].says(), "Show it");
        // A program that does not tell whose they are has none said.
        let older = [told(r#"{"name":"/review","about":"Review"}"#)];
        assert!(offered(&older, &facts, "").iter().all(|row| row.from.is_empty()));
        assert!(within(&older, &facts, "").is_empty());
    }

    #[test]
    fn only_what_the_chat_in_front_can_do_is_listed_and_run() {
        let state = J::parse(r#"{"can":["compact","clear","steer"],"options":[{"id":"model","value":"opus"},{"id":"mode","value":"default","choices":[{"id":"default"},{"id":"plan"}]}]}"#).unwrap();
        let facts = Facts { agent: "claude", state: &state };
        let agents = [told(r#"{"name":"/compact","about":"Claude's own"}"#), told(r#"{"name":"/review","about":"Review a pull request"}"#)];
        let names = |typed: &str| offered(&agents, &facts, typed).into_iter().map(|row| row.name).collect::<Vec<_>>();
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
