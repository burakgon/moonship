//! What a Plugin says of itself in the `moonship-plugin.json` at its root
//! (ADR-0080).

use crate::json::{self, Kind, Value};
use std::path::{Component, Path};

pub const FILE: &str = "moonship-plugin.json";

/// The api of plugins this Moonship knows.
const API: &str = "1";

const MEMBERS: [&str; 12] = ["api", "moonship", "id", "name", "version", "description", "agents", "icon", "skills", "panel", "screen", "commands"];
const PANEL_MEMBERS: [&str; 2] = ["name", "data"];
const SCREEN_MEMBERS: [&str; 4] = ["name", "sweep", "script", "page"];
const PAGE_MEMBERS: [&str; 2] = ["label", "path"];
const COMMAND_MEMBERS: [&str; 6] = ["id", "name", "skill", "words", "input", "script"];

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// The agents it is for, by their programs; empty for every one.
    pub agents: Vec<String>,
    pub icon: Option<String>,
    /// The folders of its skills, each with a `SKILL.md`; a skill is called
    /// by its folder's name.
    pub skills: Vec<String>,
    pub panel: Option<Panel>,
    pub screen: Option<Screen>,
    pub commands: Vec<Command>,
}

/// Its screen of each project (ADR-0082): the command of its skill that
/// sweeps it with an agent, and the script that does without one.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub name: String,
    pub sweep: Option<String>,
    pub script: Option<String>,
    /// An HTML page of its own the head opens, by its label and path.
    pub page: Option<(String, String)>,
}

/// A panel of rows beside a project, of the value `data` its commands keep
/// there (ADR-0081).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub name: String,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub id: String,
    pub name: String,
    pub run: Run,
    /// What the person is asked for, which goes behind the words.
    pub input: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Run {
    Skill { skill: String, words: String },
    Script { path: String },
}

impl Manifest {
    /// What `text` says, for a Moonship of `version`.
    pub fn parse(text: &str, version: &str) -> Result<Manifest, String> {
        read(text, version).map_err(|why| format!("{FILE}: {why}"))
    }

    /// The name a skill of its folder `path` is called by.
    pub fn skill_name(path: &str) -> &str {
        Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or(path)
    }

    pub fn command(&self, id: &str) -> Option<&Command> {
        self.commands.iter().find(|command| command.id == id)
    }
}

fn read(text: &str, version: &str) -> Result<Manifest, String> {
    let value = json::parse(text).ok_or("it is not JSON.")?;
    known(&value, &MEMBERS)?;
    let api = value.get("api").map(|api| &text[api.start..api.end]).ok_or("it says no api.")?;
    if api != API {
        return Err(format!("this Moonship knows plugins of api {API}, not {api}."));
    }
    let needs = string(&value, "moonship")?;
    let least = needs.strip_prefix(">=").ok_or_else(|| format!("moonship is {needs}, where >=VERSION is meant."))?;
    if numbers(version) < numbers(least) {
        return Err(format!("it needs Moonship {least} or newer; this is {version}."));
    }
    let id = string(&value, "id")?;
    if !valid_id(&id) {
        return Err(format!("{id} is no id: lowercase letters, digits and hyphens, a letter first, at most 48."));
    }
    let skills = strings(&value, "skills")?;
    for skill in &skills {
        inside(skill)?;
    }
    let icon = optional(&value, "icon")?;
    if let Some(icon) = &icon {
        inside(icon)?;
    }
    let names: Vec<&str> = skills.iter().map(|path| Manifest::skill_name(path)).collect();
    let commands = match value.get("commands") {
        None => Vec::new(),
        Some(Value { kind: Kind::Array(items), .. }) => items.iter().map(|item| command(item, &names)).collect::<Result<_, _>>()?,
        Some(_) => return Err("commands is not a list.".into()),
    };
    Ok(Manifest {
        id,
        name: string(&value, "name")?,
        version: string(&value, "version")?,
        description: optional(&value, "description")?.unwrap_or_default(),
        agents: agents(&value)?,
        icon,
        skills,
        panel: panel(&value)?,
        screen: screen(&value, &commands)?,
        commands,
    })
}

fn command(value: &Value, skills: &[&str]) -> Result<Command, String> {
    known(value, &COMMAND_MEMBERS)?;
    let id = string(value, "id")?;
    if !valid_id(&id) {
        return Err(format!("{id} is no id of a command: lowercase letters, digits and hyphens, a letter first, at most 48."));
    }
    let run = match (optional(value, "skill")?, optional(value, "script")?) {
        (Some(_), Some(_)) => return Err(format!("command {id} has a skill and a script; it runs one.")),
        (None, None) => return Err(format!("command {id} has neither a skill nor a script.")),
        (Some(skill), None) if !skills.contains(&skill.as_str()) => return Err(format!("command {id} names {skill}, which is no skill of this plugin.")),
        (Some(skill), None) => Run::Skill { skill, words: optional(value, "words")?.unwrap_or_default() },
        (None, Some(path)) => {
            inside(&path)?;
            Run::Script { path }
        }
    };
    Ok(Command { name: string(value, "name")?, id, run, input: optional(value, "input")? })
}

fn known(value: &Value, members: &[&str]) -> Result<(), String> {
    let Kind::Object(found) = &value.kind else { return Err("it is not an object.".into()) };
    match found.iter().find(|member| !members.contains(&member.name.as_str())) {
        Some(member) => Err(format!("{} is not a member Moonship knows.", member.name)),
        None => Ok(()),
    }
}

fn optional(value: &Value, name: &str) -> Result<Option<String>, String> {
    match value.get(name) {
        None => Ok(None),
        Some(found) => found.as_str().map(|text| Some(text.to_owned())).ok_or_else(|| format!("{name} is not a string.")),
    }
}

fn string(value: &Value, name: &str) -> Result<String, String> {
    optional(value, name)?.filter(|text| !text.trim().is_empty()).ok_or_else(|| format!("it says no {name}."))
}

fn screen(value: &Value, commands: &[Command]) -> Result<Option<Screen>, String> {
    let Some(screen) = value.get("screen") else { return Ok(None) };
    known(screen, &SCREEN_MEMBERS)?;
    let named = |name: &str, script: bool| -> Result<Option<String>, String> {
        let Some(id) = optional(screen, name)? else { return Ok(None) };
        match commands.iter().find(|command| command.id == id) {
            Some(command) if matches!(command.run, Run::Script { .. }) == script => Ok(Some(id)),
            Some(_) => Err(format!("the screen's {name} {id} is no {} command.", if script { "script" } else { "skill" })),
            None => Err(format!("the screen's {name} {id} is no command of this plugin.")),
        }
    };
    let page = match screen.get("page") {
        None => None,
        Some(page) => {
            known(page, &PAGE_MEMBERS)?;
            let path = string(page, "path")?;
            inside(&path)?;
            if !path.ends_with(".html") {
                return Err(format!("the screen's page {path} is no HTML page."));
            }
            Some((string(page, "label")?, path))
        }
    };
    Ok(Some(Screen { name: string(screen, "name")?, sweep: named("sweep", false)?, script: named("script", true)?, page }))
}

fn panel(value: &Value) -> Result<Option<Panel>, String> {
    let Some(panel) = value.get("panel") else { return Ok(None) };
    known(panel, &PANEL_MEMBERS)?;
    let data = string(panel, "data")?;
    if !valid_id(&data) {
        return Err(format!("the panel's data {data} is no name of a value."));
    }
    Ok(Some(Panel { name: string(panel, "name")?, data }))
}

/// The agents a Plugin is for, each one Moonship gives skills to; none
/// said is every one.
fn agents(value: &Value) -> Result<Vec<String>, String> {
    if value.get("agents").is_none() {
        return Ok(Vec::new());
    }
    let agents = strings(value, "agents")?;
    match agents.iter().find(|agent| !crate::agents::SETS_UP.iter().any(|known| known.name() == agent.as_str())) {
        Some(unknown) => Err(format!("agents names {unknown}, which is no agent Moonship gives skills to.")),
        None => Ok(agents),
    }
}

fn strings(value: &Value, name: &str) -> Result<Vec<String>, String> {
    let Some(Value { kind: Kind::Array(items), .. }) = value.get(name) else { return Err(format!("{name} is not a list.")) };
    items.iter().map(|item| item.as_str().map(str::to_owned).ok_or_else(|| format!("{name} holds what is not a string."))).collect()
}

/// Whether `path` names a place inside the plugin, and nothing above it.
fn inside(path: &str) -> Result<(), String> {
    let normal = !path.is_empty() && Path::new(path).components().all(|part| matches!(part, Component::Normal(_)));
    if normal { Ok(()) } else { Err(format!("{path:?} is not a path inside the plugin.")) }
}

pub fn valid_id(id: &str) -> bool {
    id.len() <= 48 && id.starts_with(|c: char| c.is_ascii_lowercase()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn numbers(version: &str) -> Vec<u32> {
    let mut numbers: Vec<u32> = version.split(['.', '-', '+']).take(3).map(|part| part.parse().unwrap_or(0)).collect();
    numbers.resize(3, 0);
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWEEP: &str = r#"{
        "api": 1,
        "moonship": ">=0.48",
        "id": "post-quantum-migrate",
        "name": "Post-Quantum Migrate",
        "version": "0.1.0",
        "description": "Find classical cryptography and plan its move to post-quantum.",
        "skills": ["skills/post-quantum-migrate"],
        "commands": [
            {"id": "sweep", "name": "Sweep", "skill": "post-quantum-migrate", "words": "sweep"},
            {"id": "check", "name": "Check technologies", "skill": "post-quantum-migrate", "input": "Technologies, as nginx tailscale"},
            {"id": "detect", "name": "Detect only", "script": "skills/post-quantum-migrate/scripts/detect.sh"}
        ]
    }"#;

    #[test]
    fn a_plugin_says_its_skills_and_commands() {
        let manifest = Manifest::parse(SWEEP, "0.48.0").unwrap();
        assert_eq!(manifest.id, "post-quantum-migrate");
        assert_eq!(manifest.name, "Post-Quantum Migrate");
        assert_eq!(manifest.skills, ["skills/post-quantum-migrate"]);
        assert_eq!(manifest.commands.len(), 3);
        assert_eq!(manifest.commands[0].run, Run::Skill { skill: "post-quantum-migrate".into(), words: "sweep".into() });
        assert_eq!(manifest.commands[1].input.as_deref(), Some("Technologies, as nginx tailscale"));
        assert_eq!(manifest.commands[2].run, Run::Script { path: "skills/post-quantum-migrate/scripts/detect.sh".into() });
    }

    #[test]
    fn a_member_this_moonship_does_not_know_is_refused() {
        let text = SWEEP.replace(r#""version": "0.1.0","#, r#""version": "0.1.0", "verison": "0.1.0","#);
        assert_eq!(Manifest::parse(&text, "0.48.0").unwrap_err(), "moonship-plugin.json: verison is not a member Moonship knows.");
    }

    #[test]
    fn another_api_or_a_newer_moonship_is_refused() {
        let text = SWEEP.replace(r#""api": 1"#, r#""api": 2"#);
        assert_eq!(Manifest::parse(&text, "0.48.0").unwrap_err(), "moonship-plugin.json: this Moonship knows plugins of api 1, not 2.");
        assert_eq!(Manifest::parse(SWEEP, "0.47.3").unwrap_err(), "moonship-plugin.json: it needs Moonship 0.48 or newer; this is 0.47.3.");
        assert!(Manifest::parse(SWEEP, "1.0.0").is_ok());
    }

    #[test]
    fn a_path_out_of_the_plugin_is_refused() {
        for path in ["../elsewhere", "/etc/passwd", "skills/../../x", ""] {
            let text = SWEEP.replace(r#""skills": ["skills/post-quantum-migrate"]"#, &format!(r#""skills": ["{path}"]"#));
            assert!(Manifest::parse(&text, "0.48.0").unwrap_err().contains("is not a path inside the plugin"), "{path}");
        }
    }

    #[test]
    fn a_command_names_a_skill_of_its_own_and_one_way_to_run() {
        let text = SWEEP.replace(r#""skill": "post-quantum-migrate", "words": "sweep""#, r#""skill": "other""#);
        assert_eq!(Manifest::parse(&text, "0.48.0").unwrap_err(), "moonship-plugin.json: command sweep names other, which is no skill of this plugin.");
        let text = SWEEP.replace(r#""words": "sweep""#, r#""words": "sweep", "script": "x.sh""#);
        assert_eq!(Manifest::parse(&text, "0.48.0").unwrap_err(), "moonship-plugin.json: command sweep has a skill and a script; it runs one.");
    }

    #[test]
    fn a_screen_names_a_skill_command_that_sweeps_and_a_script_that_does_without_an_agent() {
        let text = SWEEP.replace(r#""commands":"#, r#""screen": {"name": "Post-Quantum", "sweep": "sweep"}, "commands":"#);
        assert_eq!(Manifest::parse(&text, "0.49.0").unwrap().screen, Some(Screen { name: "Post-Quantum".into(), sweep: Some("sweep".into()), script: None, page: None }));
        let text = SWEEP.replace(r#""commands":"#, r#""screen": {"name": "P", "script": "sweep"}, "commands":"#);
        assert_eq!(Manifest::parse(&text, "0.49.0").unwrap_err(), "moonship-plugin.json: the screen's script sweep is no script command.");
        let text = SWEEP.replace(r#""commands":"#, r#""screen": {"name": "P", "sweep": "none"}, "commands":"#);
        assert_eq!(Manifest::parse(&text, "0.49.0").unwrap_err(), "moonship-plugin.json: the screen's sweep none is no command of this plugin.");
    }

    #[test]
    fn a_panel_names_the_value_it_shows() {
        let text = SWEEP.replace(r#""commands":"#, r#""panel": {"name": "Post-Quantum", "data": "scorecard"}, "commands":"#);
        assert_eq!(Manifest::parse(&text, "0.48.0").unwrap().panel, Some(Panel { name: "Post-Quantum".into(), data: "scorecard".into() }));
        let text = SWEEP.replace(r#""commands":"#, r#""panel": {"name": "Post-Quantum", "data": "Score Card"}, "commands":"#);
        assert_eq!(Manifest::parse(&text, "0.48.0").unwrap_err(), "moonship-plugin.json: the panel's data Score Card is no name of a value.");
        let text = SWEEP.replace(r#""commands":"#, r#""panel": {"name": "P", "data": "s", "html": "x"}, "commands":"#);
        assert_eq!(Manifest::parse(&text, "0.48.0").unwrap_err(), "moonship-plugin.json: html is not a member Moonship knows.");
    }

    #[test]
    fn an_id_is_lowercase_words_with_hyphens() {
        let text = SWEEP.replace(r#""id": "post-quantum-migrate""#, r#""id": "Post Quantum""#);
        assert_eq!(Manifest::parse(&text, "0.48.0").unwrap_err(), "moonship-plugin.json: Post Quantum is no id: lowercase letters, digits and hyphens, a letter first, at most 48.");
    }
}
