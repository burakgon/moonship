//! A project's actions as its computer tells them, and how each stands in
//! a workspace: what the button above the tabs, its menu, Search and the
//! keys run. An action's Terminal is known by the word it was opened with,
//! `action:test`, which its computer tells every window and phone; its end
//! is how the run went.

pub mod page;

use super::icons::Icon;
use super::projects::{array, number, text};
use crate::json::{self, Kind, Value};
use crate::wire::Facts;

/// One action of a project.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Action {
    pub id: String,
    pub name: String,
    pub command: String,
    pub icon: String,
    /// 1 to 9: the command of that number runs it; 0 for none.
    pub key: u8,
    pub opens: bool,
    /// "", "made" or "deleting".
    pub when: String,
    /// "own", "repository" or "setup".
    pub source: String,
    /// It runs by itself at its moment: one's own, the repository's that a
    /// person allowed, the setup that is ticked.
    pub on: bool,
    pub from: String,
    /// What the sheet shows of a repository's action, as its computer
    /// tells it: a press on it says so.
    pub hash: String,
    /// A repository's key the person has not yet seen on the sheet, by what
    /// its computer is told once they have: it runs nothing until then.
    pub unseen: String,
}

impl Action {
    fn read(body: &str, value: &Value) -> Option<Action> {
        let flag = |key: &str| value.get(key).is_some_and(|v| matches!(v.kind, Kind::Bool) && body.get(v.start..v.end) == Some("true"));
        let command = value.get("command")?.as_str()?.to_owned();
        // A command may have lines and tabs, and nothing else that does not
        // show.
        if command.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
            return None;
        }
        let name = text(value, "name").filter(|name| !name.trim().is_empty())?;
        Some(Action {
            id: text(value, "id").filter(|id| !id.is_empty() && id.len() <= 64)?,
            name,
            command,
            icon: text(value, "icon").unwrap_or_default(),
            key: value.get("key").and_then(|v| number(body, v)).filter(|k| (1..=9).contains(k)).unwrap_or(0) as u8,
            opens: flag("opens"),
            when: text(value, "when").unwrap_or_default(),
            source: text(value, "source").unwrap_or_default(),
            on: flag("on"),
            from: text(value, "from").unwrap_or_default(),
            hash: text(value, "hash").filter(|h| hash(h)).unwrap_or_default(),
            unseen: text(value, "unseen").filter(|h| hash(h)).unwrap_or_default(),
        })
    }

    pub fn setup(&self) -> bool {
        self.source == "setup"
    }

    pub fn shared(&self) -> bool {
        self.source == "repository"
    }

    pub fn own(&self) -> bool {
        self.source == "own"
    }

    /// The icon it is drawn with.
    pub fn glyph(&self) -> Icon {
        glyph(&self.icon)
    }

    /// What its Terminal is opened with.
    pub fn word(&self) -> String {
        format!("{}{}", crate::projects::actions::WORD, self.id)
    }
}

/// Whether a word is a SHA-256 as its computer writes it.
fn hash(word: &str) -> bool {
    word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The icon of an action's word for it.
pub fn glyph(icon: &str) -> Icon {
    match icon {
        "test" => Icon::Flask,
        "lint" => Icon::Lint,
        "build" => Icon::Hammer,
        "configure" => Icon::Wrench,
        "debug" => Icon::Bug,
        _ => Icon::Play,
    }
}

/// What a person calls an icon.
pub fn icon_name(icon: &str) -> &'static str {
    match icon {
        "test" => "Test",
        "lint" => "Lint",
        "build" => "Build",
        "configure" => "Configure",
        "debug" => "Debug",
        _ => "Run",
    }
}

/// A project's actions, the setup among them, and the one run last.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Actions {
    pub list: Vec<Action>,
    pub last: String,
}

impl Actions {
    /// Of `{"list":[…],"last":…}` on a project's row, or of the answer to
    /// `projects actions`, whose list is `actions`.
    pub fn read(body: &str, value: &Value) -> Option<Actions> {
        let items = array(value, "list").or_else(|| array(value, "actions"))?;
        let mut list: Vec<Action> = vec![];
        for item in items.iter().take(120) {
            if let Some(action) = Action::read(body, item)
                && !list.iter().any(|a| a.id == action.id)
            {
                list.push(action);
            }
        }
        Some(Actions { list, last: text(value, "last").unwrap_or_default() })
    }

    /// The ones a press runs: all of them, the setup last.
    pub fn runnable(&self) -> impl Iterator<Item = &Action> {
        self.list.iter().filter(|a| !a.setup()).chain(self.list.iter().filter(|a| a.setup()))
    }

    /// The button's: the one run last, else the first that is not the
    /// setup.
    pub fn button(&self) -> Option<&Action> {
        self.list.iter().find(|a| a.id == self.last).or_else(|| self.list.iter().find(|a| !a.setup()))
    }

    pub fn by_id(&self, id: &str) -> Option<&Action> {
        self.list.iter().find(|a| a.id == id)
    }

    /// The key that runs `action`: its own, but never a key the person's
    /// own action has, nor a repository's they have not yet seen on the
    /// sheet. None for the setup.
    pub fn key_of(&self, action: &Action) -> u8 {
        if action.setup() || !action.unseen.is_empty() || self.held(action) { 0 } else { action.key }
    }

    /// Whether `action` is a repository's whose key the person's own
    /// action has.
    pub fn held(&self, action: &Action) -> bool {
        action.shared() && action.key > 0 && self.list.iter().any(|a| a.own() && a.key == action.key)
    }

    /// The one that key `n` runs.
    pub fn keyed(&self, n: u8) -> Option<&Action> {
        self.list.iter().find(|a| n > 0 && self.key_of(a) == n)
    }
}

/// What a project's files propose, as `projects actions` answers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Told {
    pub actions: Actions,
    pub proposed: Vec<Action>,
    pub file: String,
    /// The repository's file is there but cannot be read: its actions are
    /// left out, and nothing is written over it.
    pub broken: bool,
}

impl Told {
    pub fn of(body: &str) -> Option<Told> {
        let value = json::parse(body)?;
        let actions = Actions::read(body, &value)?;
        let mut proposed: Vec<Action> = vec![];
        for item in array(&value, "proposed").unwrap_or_default().iter().take(60) {
            let Some(mut action) = Action::read(body, item) else { continue };
            // Two names can come to the same word, as test:unit and
            // test-unit do: each is told from the other by one of its own.
            let (word, mut n) = (action.id.clone(), 2);
            while proposed.iter().any(|p| p.id == action.id) {
                action.id = format!("{word}-{n}");
                n += 1;
            }
            proposed.push(action);
        }
        let broken = value.get("broken").is_some_and(|v| matches!(v.kind, Kind::Bool) && body.get(v.start..v.end) == Some("true"));
        Some(Told { actions, proposed, file: text(&value, "file").unwrap_or_default(), broken })
    }
}

/// How an action stands in a workspace: by its newest Terminal there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Not run in this workspace, or its Terminal was closed.
    Idle,
    Running(u32),
    /// It did its work.
    Done(u32),
    /// It ended with a code other than 0.
    Failed(u32, i32),
    /// Control-C or Stop ended it.
    Stopped(u32),
}

impl State {
    /// Its Terminal, if it has one.
    pub fn terminal(self) -> Option<u32> {
        match self {
            State::Idle => None,
            State::Running(id) | State::Done(id) | State::Failed(id, _) | State::Stopped(id) => Some(id),
        }
    }

    pub fn running(self) -> bool {
        matches!(self, State::Running(_))
    }

    /// What it says in a few words, for a tip or a line of `describe`.
    pub fn words(self) -> String {
        match self {
            State::Idle => "idle".into(),
            State::Running(_) => "running".into(),
            State::Done(_) => "done".into(),
            State::Failed(_, code) => format!("failed {code}"),
            State::Stopped(_) => "stopped".into(),
        }
    }
}

/// How the action `id` stands among the Terminals of a workspace, each
/// with what is told of it.
pub fn state<'a>(id: &str, terminals: impl Iterator<Item = (u32, &'a Facts)>) -> State {
    let word = format!("{}{id}", crate::projects::actions::WORD);
    let Some((terminal, facts)) = terminals.filter(|(_, facts)| facts.program == word).max_by_key(|(terminal, _)| *terminal) else { return State::Idle };
    match facts.exited {
        None => State::Running(terminal),
        Some(status) => match crate::projects::actions::exit_code(status) {
            Some(0) => State::Done(terminal),
            Some(130) | None => State::Stopped(terminal),
            Some(code) => State::Failed(terminal, code),
        },
    }
}

/// What an agent is given of an action that failed: its command, how it
/// ended and the end of what it printed. The person reads it in the
/// agent's field before sending it, as notes on a diff are.
pub fn failure_words(name: &str, command: &str, code: i32, output: &str) -> String {
    let output = clip(output, 6000);
    let command = command.lines().next().unwrap_or_default();
    format!("{name} (`{command}`) ended with {code}. The end of what it printed:\n\n```\n{output}\n```\n\nFind the cause and fix it.")
}

/// The last `most` bytes of a text, from the start of a line.
fn clip(text: &str, most: usize) -> &str {
    let text = text.trim_end();
    if text.len() <= most {
        return text;
    }
    let mut start = text.len() - most;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let cut = &text[start..];
    cut.find('\n').map_or(cut, |at| &cut[at + 1..])
}

/// The actions of each project on a row of the projects' list, by the
/// project's root.
pub fn of_row(body: &str, row: &Value) -> Option<(String, Actions)> {
    let actions = Actions::read(body, row.get("actions")?)?;
    Some((text(row, "root")?, actions))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_stands_as_its_newest_terminal_ended() {
        let facts = |program: &str, exited: Option<i32>| Facts { program: program.into(), exited, ..Facts::default() };
        let (a, b, c) = (facts("action:test", Some(256)), facts("action:test", None), facts("zsh", None));
        assert_eq!(state("test", [(4, &a), (9, &c)].into_iter()), State::Failed(4, 1));
        assert_eq!(state("test", [(4, &a), (7, &b)].into_iter()), State::Running(7));
        assert_eq!(state("dev", [(4, &a)].into_iter()), State::Idle);
        let stopped = facts("action:test", Some(2));
        assert_eq!(state("test", [(5, &stopped)].into_iter()), State::Stopped(5));
        assert!(clip(&"line\n".repeat(5000), 100).len() <= 100);
        assert_eq!(clip("ab\ncd", 3), "cd");
        assert!(clip("ünïcödé", 3).len() <= 3);
    }

    #[test]
    fn a_key_runs_the_persons_own_action_and_never_one_a_repository_gave_it() {
        // The repository's comes first in the list, with the key the
        // person's own Dev has.
        let body = r#"{"list":[{"id":"deploy","name":"Deploy","command":"./deploy","key":1,"source":"repository","on":true},{"id":"dev","name":"Dev","command":"pnpm dev","key":1,"source":"own","on":true}]}"#;
        let actions = Actions::read(body, &json::parse(body).unwrap()).unwrap();
        assert_eq!(actions.keyed(1).map(|a| a.id.as_str()), Some("dev"));
        // A repository's key the person has not seen on the sheet runs
        // nothing until they have.
        let mark = "d".repeat(64);
        let unseen = format!(r#"{{"list":[{{"id":"lint","name":"Lint","command":"pnpm lint","key":2,"source":"repository","on":true,"unseen":"{mark}"}}]}}"#);
        let actions = Actions::read(&unseen, &json::parse(&unseen).unwrap()).unwrap();
        assert_eq!(actions.keyed(2), None);
        let seen = unseen.replace(&format!(r#","unseen":"{mark}""#), "");
        let actions = Actions::read(&seen, &json::parse(&seen).unwrap()).unwrap();
        assert_eq!(actions.keyed(2).map(|a| a.id.as_str()), Some("lint"));
    }

    #[test]
    fn a_row_whose_actions_cannot_be_read_tells_none_and_an_odd_one_leaves_the_rest() {
        let body = r#"{"root":"/o","actions":{"list":[{"id":"dev","name":"Dev","command":"pnpm dev","icon":"play","key":1,"opens":true,"source":"own","on":true},{"id":"x","name":"","command":"y"},{"id":"bad","name":"Bad","command":"a\u001bb"}],"last":"dev"}}"#;
        let row = json::parse(body).unwrap();
        let (root, actions) = of_row(body, &row).unwrap();
        assert_eq!(root, "/o");
        assert_eq!(actions.list.len(), 1);
        assert_eq!(actions.button().map(|a| a.name.as_str()), Some("Dev"));
        assert_eq!(actions.keyed(1).map(|a| a.id.as_str()), Some("dev"));
        assert!(of_row("{}", &json::parse("{}").unwrap()).is_none());
    }
}
