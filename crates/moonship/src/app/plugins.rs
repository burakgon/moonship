//! The Plugins of a computer as its list of projects tells them, and the
//! word that runs one of their commands there (ADR-0081).
use crate::json::{Kind, Value};

#[derive(Clone, Debug, PartialEq)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub on: bool,
    /// Its icon's path, each command and number apart.
    pub icon: Option<String>,
    /// Its panel's name and the value it shows.
    pub panel: Option<(String, String)>,
    pub commands: Vec<Command>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub id: String,
    pub name: String,
    /// Whether an agent runs it, told a skill, rather than a script.
    pub agent: bool,
    /// What it asks for, where it asks.
    pub input: Option<String>,
}

impl Plugin {
    /// The word that runs command `command` in a Terminal of its computer,
    /// with the agent last chosen for it, or `agent`.
    pub fn word(&self, command: &str, agent: Option<&str>) -> Vec<String> {
        crate::plugins::word(&self.id, command, agent, &[])
    }
}

/// The Plugins of `root`, a list of projects, from `body`, its text: none
/// from a computer of before 0.49.
pub fn read(root: &Value) -> Option<Vec<Plugin>> {
    let Some(Value { kind: Kind::Array(items), .. }) = root.get("plugins") else { return None };
    Some(items.iter().filter_map(plugin).collect())
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name)?.as_str().map(str::to_owned)
}

fn plugin(value: &Value) -> Option<Plugin> {
    let Some(Value { kind: Kind::Array(commands), .. }) = value.get("commands") else { return None };
    let commands = commands
        .iter()
        .filter_map(|command| Some(Command { id: text(command, "id")?, name: text(command, "name")?, agent: text(command, "kind")? == "agent", input: text(command, "input") }))
        .collect();
    let panel = value.get("panel").and_then(|panel| Some((text(panel, "name")?, text(panel, "data")?)));
    Some(Plugin { id: text(value, "id")?, name: text(value, "name")?, on: matches!(value.get("on"), Some(Value { kind: Kind::Bool, start, end }) if end - start == 4), icon: text(value, "icon"), panel, commands })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_projects_tells_its_plugins_and_one_of_before_tells_none() {
        let body = r#"{"version":1,"plugins":[{"id":"sweeper","name":"Sweeper","on":true,"icon":"M 0 0 L 1 1 Z","panel":{"name":"Sweep","data":"scorecard"},"commands":[{"id":"sweep","name":"Sweep","kind":"agent","input":null},{"id":"detect","name":"Detect","kind":"script","input":"What"}]},{"id":"off","name":"Off","on":false,"icon":null,"panel":null,"commands":[]}]}"#;
        let root = crate::json::parse(body).unwrap();
        let plugins = read(&root).unwrap();
        assert_eq!(plugins[0], Plugin {
            id: "sweeper".into(),
            name: "Sweeper".into(),
            on: true,
            icon: Some("M 0 0 L 1 1 Z".into()),
            panel: Some(("Sweep".into(), "scorecard".into())),
            commands: vec![
                Command { id: "sweep".into(), name: "Sweep".into(), agent: true, input: None },
                Command { id: "detect".into(), name: "Detect".into(), agent: false, input: Some("What".into()) },
            ],
        });
        assert!(!plugins[1].on && plugins[1].icon.is_none() && plugins[1].panel.is_none());
        assert_eq!(plugins[0].word("sweep", Some("codex")), ["plugin:sweeper:sweep", "--agent", "codex"]);
        assert!(read(&crate::json::parse(r#"{"version":1}"#).unwrap()).is_none());
    }
}
