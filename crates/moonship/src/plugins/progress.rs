//! What a Plugin's run did, step by step, and what it found, for the screen
//! of its Project (ADR-0082): a line of JSON for each thing told, appended,
//! so that a script and an agent can tell at once and lose nothing. Any
//! program may write it; what is read of it is capped and cleaned, and a
//! button only names what the Plugin's manifest has.

use super::manifest::Manifest;
use super::panel::{Tone, clean, clean_to};
use crate::json::{self, Kind, Value, quoted};
use std::path::Path;

/// The most a run's file may be, steps it shows, findings it shows, and
/// characters of a finding's longer words.
const LARGEST: u64 = 1 << 20;
pub const MOST_STEPS: usize = 300;
pub const MOST_FINDINGS: usize = 500;
const LONG: usize = 2000;
/// The most characters of a command's input a button gives.
const INPUT: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Progress {
    /// When it began, in seconds since 1970, and who runs it: `script` or
    /// an agent.
    pub began: u64,
    pub by: String,
    pub ended: bool,
    pub steps: Vec<Step>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub id: String,
    pub label: String,
    pub state: State,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Running,
    Done,
    Failed,
    Skipped,
}

impl State {
    fn of(word: &str) -> Option<State> {
        Some(match word {
            "waiting" => State::Waiting,
            "running" => State::Running,
            "done" => State::Done,
            "failed" => State::Failed,
            "skipped" => State::Skipped,
            _ => return None,
        })
    }

    pub fn word(self) -> &'static str {
        match self {
            State::Waiting => "waiting",
            State::Running => "running",
            State::Done => "done",
            State::Failed => "failed",
            State::Skipped => "skipped",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub id: String,
    pub tone: Tone,
    pub title: String,
    pub detail: String,
    pub evidence: String,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub label: String,
    pub does: Does,
}

/// What a button does: only what Moonship knows how to do, each checked
/// again where it is done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
    /// A command of the Plugin, with input.
    Run { command: String, input: String },
    /// The chosen agent is told a skill of the Plugin and these words.
    Ask { skill: String, text: String },
    Copy(String),
    /// A file of the Project, by its path in it, at a line.
    Open { path: String, line: u32 },
    /// An http(s) address, in Moonship's browser.
    Link(String),
    /// An HTML file of the Plugin or of the Project's reports/, in
    /// Moonship's browser.
    Page(String),
}

/// What `text`, a run's file, tells: each line in turn, those that are no
/// such line passed over.
pub fn fold(text: &str) -> Progress {
    let mut progress = Progress::default();
    for line in text.lines() {
        let Some(event) = json::parse(line) else { continue };
        if let Some(began) = event.get("begin") {
            progress = Progress { began: number(line, began), by: word(&event, "by"), ..Progress::default() };
        } else if event.get("end").is_some() {
            progress.ended = true;
        } else if let Some(id) = event.get("step").and_then(Value::as_str) {
            let Some(state) = event.get("state").and_then(Value::as_str).and_then(State::of) else { continue };
            let (label, detail) = (word(&event, "label"), clean_to(event.get("detail").and_then(Value::as_str).unwrap_or_default(), LONG));
            let room = progress.steps.len() < MOST_STEPS;
            match progress.steps.iter_mut().find(|step| step.id == id) {
                Some(step) => {
                    step.state = state;
                    if !label.is_empty() {
                        step.label = label;
                    }
                    step.detail = detail;
                }
                None if room => progress.steps.push(Step { id: clean(id), label: if label.is_empty() { clean(id) } else { label }, state, detail }),
                None => {}
            }
        } else if let Some(found) = event.get("finding") {
            let Some(finding) = finding_of(line, found) else { continue };
            let room = progress.findings.len() < MOST_FINDINGS;
            match progress.findings.iter_mut().find(|was| was.id == finding.id) {
                Some(was) => *was = finding,
                None if room => progress.findings.push(finding),
                None => {}
            }
        }
    }
    progress
}

fn number(line: &str, value: &Value) -> u64 {
    if matches!(value.kind, Kind::Number) { line[value.start..value.end].parse().unwrap_or(0) } else { 0 }
}

fn word(value: &Value, name: &str) -> String {
    value.get(name).and_then(Value::as_str).map(clean).unwrap_or_default()
}

fn finding_of(line: &str, value: &Value) -> Option<Finding> {
    let id = value.get("id").and_then(Value::as_str).filter(|id| !id.trim().is_empty())?;
    let title = word(value, "title");
    let actions = match value.get("actions") {
        Some(Value { kind: Kind::Array(items), .. }) => items.iter().filter_map(|item| action_of(line, item)).take(6).collect(),
        _ => Vec::new(),
    };
    let long = |name: &str| clean_to(value.get(name).and_then(Value::as_str).unwrap_or_default(), LONG);
    Some(Finding { id: clean(id), tone: Tone::of(&word(value, "tone")), title: if title.is_empty() { clean(id) } else { title }, detail: long("detail"), evidence: long("evidence"), actions })
}

/// A button as it was written, if it is one Moonship knows and its words
/// are of the shape each needs; what it names is checked where it is done.
fn action_of(line: &str, value: &Value) -> Option<Action> {
    let label = word(value, "label");
    let text = |name: &str| value.get(name).and_then(Value::as_str).unwrap_or_default();
    let does = match text("do") {
        "run" => Does::Run { command: clean(text("command")), input: clean_to(text("input"), INPUT) },
        "ask" => Does::Ask { skill: clean(text("skill")), text: clean_to(text("text"), LONG) },
        "copy" => Does::Copy(text("text").chars().filter(|c| *c == '\n' || !c.is_control()).take(LONG).collect()),
        "open" => Does::Open { path: inside(text("path"))?, line: value.get("line").map_or(0, |at| u32::try_from(number(line, at)).unwrap_or(0)) },
        "link" => Does::Link(Some(text("url")).filter(|url| (url.starts_with("https://") || url.starts_with("http://")) && !url.contains(char::is_whitespace))?.to_owned()),
        "page" => Does::Page(inside(text("path")).filter(|path| path.ends_with(".html"))?),
        _ => return None,
    };
    (!label.is_empty()).then_some(Action { label, does })
}

/// `path` where it stays inside whatever it is of: relative, without `..`.
fn inside(path: &str) -> Option<String> {
    let as_path = Path::new(path);
    let fine = !path.is_empty() && as_path.is_relative() && as_path.components().all(|part| matches!(part, std::path::Component::Normal(_)));
    fine.then(|| path.to_owned())
}

/// Begins a run anew in `file`: what was told of the one before goes.
pub fn begin(file: &Path, by: &str) -> Result<(), String> {
    let line = format!("{{\"begin\":{},\"by\":{}}}\n", crate::core::seconds(), quoted(&clean(by)));
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    super::install::write(file, line.as_bytes())
}

pub fn end(file: &Path) -> Result<(), String> {
    append(file, &format!("{{\"end\":{}}}", crate::core::seconds()))
}

/// Tells that step `id` is now `state`.
pub fn step(file: &Path, id: &str, state: &str, label: &str, detail: &str) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err("A step needs an id.".into());
    }
    let state = State::of(state).ok_or_else(|| format!("{state} is no state of a step: waiting, running, done, failed or skipped."))?;
    append(file, &format!("{{\"step\":{},\"state\":\"{}\",\"label\":{},\"detail\":{}}}", quoted(&clean(id)), state.word(), quoted(&clean(label)), quoted(&clean_to(detail, LONG))))
}

/// Tells finding `value`, JSON, its buttons checked against the Plugin's
/// `manifest`; one with the id of another takes its place.
pub fn finding(file: &Path, manifest: &Manifest, value: &str) -> Result<(), String> {
    let value = value.trim();
    let parsed = json::parse(value).ok_or("The finding is not JSON.")?;
    let mut finding = finding_of(value, &parsed).ok_or("A finding needs an id.")?;
    for action in &mut finding.actions {
        match &mut action.does {
            Does::Run { command, input } => match manifest.commands.iter().find(|known| known.id == *command) {
                None => return Err(format!("{} has no command {command}.", manifest.id)),
                Some(known) if known.input.is_none() && !input.is_empty() => return Err(format!("{} takes no input.", known.name)),
                Some(_) => {}
            },
            Does::Ask { skill, .. } => {
                let skills: Vec<&str> = manifest.skills.iter().map(|skill| Manifest::skill_name(skill)).collect();
                if skill.is_empty() {
                    *skill = skills.first().map(|first| (*first).to_owned()).ok_or_else(|| format!("{} has no skill to ask with.", manifest.id))?;
                }
                if !skills.contains(&skill.as_str()) {
                    return Err(format!("{} has no skill {skill}.", manifest.id));
                }
            }
            _ => {}
        }
    }
    if let Some(Value { kind: Kind::Array(items), .. }) = parsed.get("actions")
        && items.len() != finding.actions.len()
    {
        return Err("A button of the finding is none Moonship knows: run, ask, copy, open, link or page, each with its label.".into());
    }
    append(file, &format!("{{\"finding\":{}}}", finding_json(&finding)))
}

fn finding_json(finding: &Finding) -> String {
    let tone = match finding.tone {
        Tone::Good => "good",
        Tone::Bad => "bad",
        Tone::Warn => "warn",
        Tone::Unknown => "unknown",
    };
    let actions: Vec<String> = finding.actions.iter().map(|action| {
        let does = match &action.does {
            Does::Run { command, input } => format!(r#""do":"run","command":{},"input":{}"#, quoted(command), quoted(input)),
            Does::Ask { skill, text } => format!(r#""do":"ask","skill":{},"text":{}"#, quoted(skill), quoted(text)),
            Does::Copy(text) => format!(r#""do":"copy","text":{}"#, quoted(text)),
            Does::Open { path, line } => format!(r#""do":"open","path":{},"line":{line}"#, quoted(path)),
            Does::Link(url) => format!(r#""do":"link","url":{}"#, quoted(url)),
            Does::Page(path) => format!(r#""do":"page","path":{}"#, quoted(path)),
        };
        format!(r#"{{"label":{},{does}}}"#, quoted(&action.label))
    }).collect();
    format!(
        r#"{{"id":{},"tone":"{tone}","title":{},"detail":{},"evidence":{},"actions":[{}]}}"#,
        quoted(&finding.id), quoted(&finding.title), quoted(&finding.detail), quoted(&finding.evidence), actions.join(",")
    )
}

/// Adds `line` at the end of `file` in one write, so that two who tell at
/// once each keep theirs; refused once the file is as large as a run may be.
fn append(file: &Path, line: &str) -> Result<(), String> {
    if std::fs::metadata(file).is_ok_and(|meta| meta.len() + line.len() as u64 > LARGEST) {
        return Err("This run told more than 1 MiB. Begin it again.".into());
    }
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(file).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut out, format!("{line}\n").as_bytes()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::store::tests::Lab;

    fn sweeper() -> Manifest {
        Manifest::parse(r#"{"api": 1, "moonship": ">=0.48", "id": "sweeper", "name": "Sweeper", "version": "1", "skills": ["skills/sweeper"],
            "commands": [{"id": "check", "name": "Check", "skill": "sweeper", "input": "What"}, {"id": "sweep", "name": "Sweep", "skill": "sweeper"}]}"#, "9.0.0").unwrap()
    }

    #[test]
    fn a_run_tells_each_step_as_it_was_told_last_and_each_finding_once() {
        let lab = Lab::new("progress");
        let file = lab.at("run");
        begin(&file, "claude").unwrap();
        step(&file, "openssh", "running", "OpenSSH", "").unwrap();
        step(&file, "nginx", "waiting", "", "").unwrap();
        step(&file, "openssh", "done", "", "2 found").unwrap();
        let found = r#"{"id": "ssh-kex", "tone": "bad", "title": "SSH offers classical key exchange first", "evidence": "~/.ssh/config:4",
            "actions": [{"label": "Check on the wire", "do": "run", "command": "check", "input": "openssh"}, {"label": "Plan the fix", "do": "ask", "text": "fix ssh-kex"},
                        {"label": "Copy", "do": "copy", "text": "ssh -Q kex"}, {"label": "Open", "do": "open", "path": ".ssh/config", "line": 4}, {"label": "Guide", "do": "link", "url": "https://www.openssh.com/pq.html"}]}"#;
        finding(&file, &sweeper(), found).unwrap();
        finding(&file, &sweeper(), r#"{"id": "ssh-kex", "tone": "good", "title": "Fixed"}"#).unwrap();
        end(&file).unwrap();
        let progress = fold(&std::fs::read_to_string(&file).unwrap());
        assert_eq!((progress.by.as_str(), progress.ended), ("claude", true));
        let steps: Vec<(&str, &str, State, &str)> = progress.steps.iter().map(|step| (step.id.as_str(), step.label.as_str(), step.state, step.detail.as_str())).collect();
        assert_eq!(steps, [("openssh", "OpenSSH", State::Done, "2 found"), ("nginx", "nginx", State::Waiting, "")]);
        assert_eq!(progress.findings.len(), 1);
        assert_eq!((progress.findings[0].tone, progress.findings[0].title.as_str()), (Tone::Good, "Fixed"));
        // Begun again, the run before is gone.
        begin(&file, "script").unwrap();
        assert_eq!(fold(&std::fs::read_to_string(&file).unwrap()), Progress { began: fold(&std::fs::read_to_string(&file).unwrap()).began, by: "script".into(), ..Progress::default() });
    }

    #[test]
    fn a_button_is_one_moonship_knows_and_names_only_what_the_plugin_has() {
        let lab = Lab::new("progress-buttons");
        let file = lab.at("run");
        let refused = |value: &str| finding(&file, &sweeper(), value).unwrap_err();
        assert_eq!(refused(r#"{"id": "a", "actions": [{"label": "Wipe", "do": "run", "command": "wipe"}]}"#), "sweeper has no command wipe.");
        assert_eq!(refused(r#"{"id": "a", "actions": [{"label": "Ask", "do": "ask", "skill": "other", "text": "x"}]}"#), "sweeper has no skill other.");
        assert_eq!(refused(r#"{"id": "a", "actions": [{"label": "Wipe", "do": "run", "command": "sweep", "input": "x"}]}"#), "Sweep takes no input.");
        for button in [r#"{"label": "Run", "do": "shell", "text": "rm -rf ~"}"#, r#"{"label": "Etc", "do": "open", "path": "../../etc/hosts"}"#, r#"{"label": "Etc", "do": "open", "path": "/etc/hosts"}"#, r#"{"label": "File", "do": "link", "url": "file:///etc/hosts"}"#, r#"{"label": "Page", "do": "page", "path": "x.sh"}"#, r#"{"do": "copy", "text": "x"}"#] {
            assert!(refused(&format!(r#"{{"id": "a", "actions": [{button}]}}"#)).starts_with("A button of the finding is none Moonship knows"), "{button}");
        }
        finding(&file, &sweeper(), r#"{"id": "a", "actions": [{"label": "Ask", "do": "ask", "text": "x"}, {"label": "Explainer", "do": "page", "path": "explainer/index.html"}]}"#).unwrap();
        let progress = fold(&std::fs::read_to_string(&file).unwrap());
        assert_eq!(progress.findings[0].actions.iter().map(|action| action.does.clone()).collect::<Vec<_>>(), [Does::Ask { skill: "sweeper".into(), text: "x".into() }, Does::Page("explainer/index.html".into())]);
    }

    #[test]
    fn two_that_tell_at_once_each_keep_all_they_told_and_what_any_program_wrote_is_capped() {
        let lab = Lab::new("progress-two");
        let file = lab.at("run");
        begin(&file, "script").unwrap();
        let tellers: Vec<_> = ["script", "agent"].into_iter().map(|who| {
            let file = file.clone();
            std::thread::spawn(move || (0..200).for_each(|n| finding(&file, &sweeper(), &format!(r#"{{"id": "{who}-{n}", "title": "{n}"}}"#)).unwrap()))
        }).collect();
        tellers.into_iter().for_each(|teller| teller.join().unwrap());
        assert_eq!(fold(&std::fs::read_to_string(&file).unwrap()).findings.len(), 400);
        let mut many = String::from("{\"begin\":1,\"by\":\"x\"}\n");
        for n in 0..400 {
            many += &format!("{{\"step\":\"s{n}\",\"state\":\"done\",\"label\":\"a\\u001b[31m\\nb\"}}\nnot json\n");
        }
        let progress = fold(&many);
        assert_eq!((progress.steps.len(), progress.steps[0].label.as_str()), (MOST_STEPS, "a[31m b"));
    }
}
