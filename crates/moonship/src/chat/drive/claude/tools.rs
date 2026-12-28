//! What Claude Code's tools do, as the rows of a chat say it, what of it goes
//! on past its result, and the list of tasks it keeps with some of them.

use super::shown_path;
use crate::chat::js::J;
use crate::chat::ran::TAME;

/// A tool's step: the kind of thing it is, its title while it runs and once
/// it ran, and what it is done to.
pub(in crate::chat::drive) fn describe(name: &str, input: &J, folder: &str) -> (&'static str, String, String, String) {
    let rel = |key: &str| shown_path(input.str(key).unwrap_or_default(), folder);
    let s = |key: &str| input.str(key).unwrap_or_default().to_owned();
    let (verb, doing, done, what) = match name {
        "Bash" => ("run", "Running", "Ran", s("command")),
        "Monitor" => ("run", "Watching", "Watched", s("command")),
        "Read" => ("read", "Reading", "Read", rel("file_path")),
        "Edit" | "MultiEdit" => ("edit", "Editing", "Edited", rel("file_path")),
        "Write" => ("edit", "Writing", "Wrote", rel("file_path")),
        "NotebookEdit" => ("edit", "Editing", "Edited", rel("notebook_path")),
        "Grep" => ("search", "Searching", "Searched", s("pattern")),
        "Glob" => ("search", "Finding", "Found", s("pattern")),
        "WebFetch" => ("fetch", "Fetching", "Fetched", s("url")),
        "WebSearch" => ("fetch", "Searching the web", "Searched the web", s("query")),
        "Task" | "Agent" => ("agent", "Asking a sub-agent", "Asked a sub-agent", s("description")),
        "Workflow" => ("agent", RUNNING, "Ran a workflow", flow_name(input)),
        "SendMessage" => ("tool", "Sending a message", "Sent a message", s("summary")),
        "ToolSearch" => ("tool", "Looking for tools", "Looked for tools", s("query").trim_start_matches("select:").replace(',', ", ")),
        "Skill" => ("tool", "Using a skill", "Used a skill", s("skill")),
        "TaskStop" | "KillShell" => ("tool", "Stopping a task", "Stopped a task", String::new()),
        "TaskOutput" | "BashOutput" => ("tool", "Looking at a task", "Looked at a task", String::new()),
        "PushNotification" => ("tool", "Sending you a notification", "Sent you a notification", s("message")),
        "ListAgents" => ("tool", "Looking for other agents", "Looked for other agents", String::new()),
        _ => match name.strip_prefix("mcp__").and_then(|rest| rest.split_once("__")) {
            Some((server, tool)) => ("tool", "Calling", "Called", format!("{server} · {tool}")),
            None => ("tool", "Using", "Used", name.to_owned()),
        },
    };
    (verb, doing.to_owned(), done.to_owned(), what)
}

/// The title of a step that began a run of a workflow, while that goes on.
const RUNNING: &str = "Running a workflow";

/// What a workflow is called: by its name, else as the script that is given
/// with the call says at its beginning.
fn flow_name(input: &J) -> String {
    let given = input.str("name").map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned);
    let script = || {
        let meta = input.str("script")?.split_once("meta")?.1;
        let meta: String = meta.chars().take(2000).collect();
        let says = |key: &str| {
            let after = meta.split_once(&format!("{key}:"))?.1.trim_start();
            let quote = after.chars().next().filter(|quote| matches!(quote, '\'' | '"' | '`'))?;
            after[1..].split(quote).next().map(str::trim).filter(|said| !said.is_empty()).map(str::to_owned)
        };
        says("name").or_else(|| says("description"))
    };
    let file = || input.str("scriptPath").and_then(|path| path.rsplit('/').next()).map(|file| file.trim_end_matches(".js").to_owned());
    given.or_else(script).or_else(file).and_then(|name| line(&name)).unwrap_or_default()
}

/// The most of the agent's own words on a step.
const ABOUT: usize = 200;

/// The step of a tool Claude calls, as it begins: with what Claude says it is
/// for, where it says so (`about`).
pub(in crate::chat::drive) fn begun(id: &str, name: &str, input: &J, folder: &str) -> J {
    let (verb, doing, _, what) = describe(name, input, folder);
    let mut item = J::obj().with("id", id).with("kind", "step").with("verb", verb).with("title", doing).with("what", what).with("state", "doing");
    if let Some(about) = input.str("description").filter(|_| matches!(name, "Bash" | "Monitor")).and_then(line) {
        item.set("about", about);
    }
    if matches!(name, "SendMessage" | "ToolSearch" | "TaskStop" | "KillShell" | "TaskOutput" | "BashOutput" | "PushNotification" | "ListAgents") {
        item.set(TAME, true);
    }
    if let Some(seeks) = seeks(name, input) {
        item.set(crate::chat::found::SEEKS, seeks);
    }
    if item.get(TAME).is_none() {
        crate::chat::given::takes(&mut item, input);
    }
    learns(&mut item, asked(input));
    item
}

/// How one of Claude's own searches says what it found; none of one that only
/// counts, or names no lines.
fn seeks(name: &str, input: &J) -> Option<J> {
    let mut seeks = match (name, input.str("output_mode").unwrap_or("files_with_matches")) {
        ("Glob", _) | ("Grep", "files_with_matches") => J::obj().with("files", true),
        ("Grep", "content") if !matches!(input.get("-n"), Some(J::Bool(false))) => J::obj().with("places", true),
        _ => return None,
    };
    for (key, from) in [("pattern", "pattern"), ("in", "path")] {
        if let Some(said) = input.str(from).filter(|said| !said.is_empty()) {
            seeks.set(key, said);
        }
    }
    Some(seeks)
}

/// What is told of a sub-agent on its step (0.51), each once it is known:
/// its kind, its model and how hard that thinks, the tokens it holds, how many
/// tools it used, what it was given, Claude's name for it (`id`), and whether
/// its conversation can be read (`opens`). Of a workflow the name of its run
/// ([`RUN`]) and its phases with their members (`flow`).
pub(in crate::chat) const AGENT: &str = "agent";

/// Claude's name for a run of a workflow, on the step that began it. It is for
/// this program alone.
pub(in crate::chat) const RUN: &str = "run";

/// What Claude asks for as it begins a sub-agent, or sends one a message.
pub(in crate::chat::drive) fn asked(input: &J) -> J {
    let said = |key: &str| input.str(key).map(str::trim).filter(|said| !said.is_empty());
    let mut agent = J::obj();
    if let Some(kind) = said("subagent_type") {
        agent.set("type", kind);
    }
    if let Some(model) = said("model").filter(|model| *model != "inherit") {
        agent.set("model", model_called(model));
    }
    if let Some(task) = said("prompt").or_else(|| said("message")) {
        agent.set("task", task);
    }
    agent
}

/// A model as people call it, also one that is asked for by its family alone.
fn model_called(model: &str) -> String {
    let name = super::model_name(model);
    match name.split_at_checked(1) {
        Some((first, rest)) if name == model && model.bytes().all(|b| b.is_ascii_lowercase()) => first.to_uppercase() + rest,
        _ => name,
    }
}

/// Adds what is known now of the sub-agent of `step`; whether that is more,
/// or another, than was told of it. Of any other step nothing is.
pub(in crate::chat) fn learns(step: &mut J, more: J) -> bool {
    if step.str("verb") != Some("agent") || more.members().is_empty() {
        return false;
    }
    let before = step.get(AGENT).cloned();
    let mut agent = before.clone().unwrap_or_else(J::obj);
    for (key, value) in more.members() {
        agent.set(key, value.clone());
    }
    let new = before.as_ref() != Some(&agent);
    step.set(AGENT, agent);
    new
}

fn is_flow(result: &J) -> bool {
    result.str("taskType") == Some("local_workflow")
}

/// What the result of the tool that began a sub-agent says of it.
pub(in crate::chat::drive) fn told_of(result: &J) -> J {
    let mut agent = J::obj();
    if let Some(id) = result.str("agentId").or_else(|| result.str("resumedAgentId")).filter(|id| !id.is_empty()) {
        agent.set("id", id);
        agent.set("opens", true);
    }
    if let Some(run) = result.str("runId").filter(|run| is_flow(result) && crate::chat::drive::flows::valid(run)) {
        agent.set(RUN, run);
    }
    if let Some(kind) = result.str("agentType").filter(|kind| !kind.is_empty()) {
        agent.set("type", kind);
    }
    if let Some(model) = result.str("resolvedModel").filter(|model| !model.is_empty()) {
        agent.set("model", model_called(model));
    }
    for (key, of) in [("tokens", "totalTokens"), ("uses", "totalToolUseCount")] {
        if let Some(count) = result.num(of).filter(|count| *count > 0.0) {
            agent.set(key, count);
        }
    }
    agent
}

/// What a frame of Claude Code's says a sub-agent used so far.
pub(in crate::chat::drive) fn used(usage: Option<&J>) -> J {
    let mut agent = J::obj();
    for (key, of) in [("tokens", "total_tokens"), ("uses", "tool_uses")] {
        if let Some(count) = usage.and_then(|usage| usage.num(of)).filter(|count| *count > 0.0) {
            agent.set(key, count);
        }
    }
    agent
}

/// Words on one line, not too long; none of nothing.
pub(in crate::chat::drive) fn line(words: &str) -> Option<String> {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let long = line.char_indices().nth(ABOUT).map(|(at, _)| at);
    match long {
        Some(at) => Some(format!("{}…", line[..at].trim_end())),
        None => Some(line).filter(|line| !line.is_empty()),
    }
}

/// What an agent wrote over a command it runs, in a comment of the shell's:
/// none where the command is that comment, or the line that names its shell.
pub(in crate::chat) fn written_over(command: &str) -> Option<String> {
    let (first, rest) = command.trim_start().split_once('\n')?;
    let words = first.strip_prefix('#').filter(|words| !words.starts_with('!') && !rest.trim().is_empty())?;
    line(words.trim_start_matches('#'))
}

/// What a step is called where another one speaks of it: Claude's words on
/// it, else what it is done to.
pub(in crate::chat) fn called(item: &J) -> String {
    let said = item.str("about").or_else(|| item.str("what")).unwrap_or_default();
    line(said.lines().next().unwrap_or_default()).unwrap_or_default()
}

/// That the work called `name` ended, as `how`, for the line which says why its
/// agent goes on.
pub(in crate::chat) fn ended(name: &str, how: Option<&str>) -> String {
    match how {
        _ if name.is_empty() => "Work in the background ended.".into(),
        Some("failed") => format!("“{name}” failed."),
        Some("killed" | "stopped") => format!("“{name}” was stopped."),
        _ => format!("“{name}” ended."),
    }
}

/// The task a tool is about that stops one or looks at one.
pub(in crate::chat::drive) fn task_asked<'a>(name: &str, input: &'a J) -> Option<&'a str> {
    let of = matches!(name, "TaskStop" | "KillShell" | "TaskOutput" | "BashOutput");
    ["task_id", "shell_id", "bash_id"].iter().find_map(|key| input.str(key)).filter(|_| of)
}

/// Whether what a tool began goes on past its `result`, and what Claude knows
/// it by, "" where it does not say: a command in the background, a monitor, a
/// sub-agent, and one that had stopped and that a message set to work again.
pub(in crate::chat::drive) fn goes_on(name: &str, result: &J) -> Option<String> {
    let told = |key: &str| result.str(key).filter(|id| !id.is_empty()).map(str::to_owned);
    match name {
        "Monitor" => told("taskId"),
        "SendMessage" => told("resumedAgentId"),
        _ => told("backgroundTaskId").or_else(|| {
            let on = result.flag("isAsync") || result.str("status") == Some("async_launched") || name == "Skill" && result.flag("background");
            on.then(|| told(if is_flow(result) { "taskId" } else { "agentId" }).unwrap_or_default())
        }),
    }
}

/// The step of a tool whose work goes on by itself. A message that set a
/// sub-agent to work again is that sub-agent's work from there on.
pub(in crate::chat::drive) fn on(mut item: J, name: &str, began: f64) -> J {
    if name == "SendMessage" {
        item.set("verb", "agent");
        item.set("title", "Asking a sub-agent");
        item.set(TAME, false);
    }
    item.with("background", true).with("began", began.round())
}

/// The step of a message that set a sub-agent to work again goes by the name
/// that one was begun with, then by the message (0.52): several that were told
/// the same can be told apart.
pub(in crate::chat::drive) fn again(item: &mut J, name: &str) {
    let said = item.str("what").unwrap_or_default();
    if name.is_empty() || said == name {
        return;
    }
    let both = if said.is_empty() { name.to_owned() } else { format!("{name} · {said}") };
    item.set("what", both);
}

/// The title of a step of `name` that ended.
pub(in crate::chat::drive) fn done(item: &J, name: &str, input: &J, folder: &str) -> String {
    if name == "Workflow" || item.str("title") == Some(RUNNING) {
        return "Ran a workflow".into();
    }
    if item.str("verb") == Some("agent") { "Asked a sub-agent".into() } else { describe(name, input, folder).2 }
}

/// Whether a sub-agent that Claude's notice says ended waits for work of its
/// own in the background, after which it may go on by itself.
pub(in crate::chat::drive) fn waits(summary: &str) -> bool {
    summary.trim_end().ends_with("is waiting on its own background work")
}

/// What Claude's notice says of a sub-agent beside how it ended: why it
/// failed, without what only a log needs, or that it waits.
pub(in crate::chat::drive) fn why_ended(how: &str, summary: &str) -> Option<String> {
    if how != "failed" {
        return waits(summary).then(|| "Its own work in the background goes on.".to_owned());
    }
    let why = summary.split_once("\" failed: ")?.1;
    let why = why.strip_prefix("Agent terminated early due to an API error: ").unwrap_or(why);
    line(why.split(" (error type ").next().unwrap_or(why))
}

/// The tasks Claude Code keeps a list of (`TaskCreate`, `TaskUpdate`; before
/// them `TodoWrite`): the plan of the chat.
#[derive(Debug, Default)]
pub(in crate::chat::drive) struct Tasks(Vec<Task>);

#[derive(Debug, Default, Clone, PartialEq)]
struct Task {
    id: String,
    subject: String,
    /// Its words while it is under way ("Running the tests").
    does: String,
    state: &'static str,
}

impl Task {
    fn new(id: String, input: &J, subject: &str, state: &'static str) -> Task {
        Task { id, subject: input.str(subject).unwrap_or_default().to_owned(), does: input.str("activeForm").unwrap_or_default().to_owned(), state }
    }
}

/// How a task stands, in the words of a plan.
fn stands(status: Option<&str>) -> &'static str {
    match status {
        Some("completed") => "done",
        Some("in_progress") => "doing",
        _ => "next",
    }
}

impl Tasks {
    /// Another turn begins: a list that is all done is over, while one with
    /// something left goes on, with what of it is done.
    pub fn turns(&mut self) {
        if self.0.iter().all(|task| task.state == "done") {
            self.0.clear();
        }
    }

    /// Whether `name` is one of the tools it is kept with: none of them is a
    /// step.
    pub fn keeps(name: &str) -> bool {
        matches!(name, "TodoWrite" | "TaskCreate" | "TaskUpdate" | "TaskList" | "TaskGet")
    }

    /// Claude wrote the whole list anew.
    pub fn written(&mut self, input: &J) {
        self.0 = input.arr("todos").iter().map(|t| Task::new(String::new(), t, "content", stands(t.str("status")))).collect();
    }

    /// What came of one of them; whether the list is another now.
    pub fn came(&mut self, name: &str, input: &J, result: &J) -> bool {
        match name {
            "TaskCreate" => {
                let Some(id) = result.get("task").and_then(|task| task.str("id")).map(str::to_owned) else { return false };
                // Its numbers begin anew once every one before is done.
                self.0.retain(|task| task.id != id);
                self.0.push(Task::new(id, input, "subject", "next"));
                true
            }
            "TaskUpdate" if result.flag("success") => {
                let id = input.str("taskId").unwrap_or_default();
                if input.str("status") == Some("deleted") {
                    let before = self.0.len();
                    self.0.retain(|task| task.id != id);
                    return self.0.len() != before;
                }
                let Some(task) = self.0.iter_mut().find(|task| task.id == id) else { return false };
                let before = task.clone();
                if let Some(anew) = input.str("subject") {
                    anew.clone_into(&mut task.subject);
                }
                if let Some(anew) = input.str("activeForm") {
                    anew.clone_into(&mut task.does);
                }
                if let Some(status) = input.str("status") {
                    task.state = stands(Some(status));
                }
                before != *task
            }
            _ => false,
        }
    }

    /// The plan of the turn `turn`.
    pub fn plan(&self, turn: &str) -> J {
        let step = |task: &Task| {
            let step = J::obj().with("text", task.subject.as_str()).with("state", task.state);
            if task.does.is_empty() || task.does == task.subject { step } else { step.with("does", task.does.as_str()) }
        };
        let steps = self.0.iter().map(step).collect();
        J::obj().with("id", format!("plan-{turn}")).with("kind", "plan").with("steps", J::Arr(steps)).with("turn", turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workflow_goes_by_its_name_and_its_step_keeps_the_run_it_began() {
        let called = |input: &str| describe("Workflow", &J::parse(input).unwrap(), "/orbit").3;
        assert_eq!(called(r#"{"script":"export const meta = {\n  name: 'review-orbit',\n  description: \"Looks\",\n}\nphase('Review')"}"#), "review-orbit");
        assert_eq!(called(r#"{"script":"export const meta = { description: \"Looks twice\" }"}"#), "Looks twice");
        assert_eq!((called(r#"{"name":"tidy"}"#), called(r#"{"scriptPath":"/tmp/flows/tidy.js"}"#), called("{}")), ("tidy".into(), "tidy".into(), String::new()));
        let result = J::parse(r#"{"status":"async_launched","taskType":"local_workflow","taskId":"w1","runId":"wf_1-2"}"#).unwrap();
        assert_eq!((goes_on("Workflow", &result).as_deref(), told_of(&result).text()), (Some("w1"), r#"{"run":"wf_1-2"}"#.to_owned()));
        let step = begun("t", "Workflow", &J::parse(r#"{"name":"tidy"}"#).unwrap(), "/orbit");
        // Where it is told of by its step alone, too.
        assert_eq!((done(&step, "Workflow", &J::obj(), ""), done(&step, "Agent", &J::obj(), "")), ("Ran a workflow".into(), "Ran a workflow".into()));
    }

    fn asked_for(input: &str) -> String {
        asked(&J::parse(input).unwrap()).text()
    }

    #[test]
    fn what_a_sub_agent_was_begun_as_is_named_as_people_name_it() {
        assert_eq!(asked_for(r#"{"subagent_type":"Explore","model":"haiku","prompt":" Look. "}"#), r#"{"type":"Explore","model":"Haiku","task":"Look."}"#);
        assert_eq!(asked_for(r#"{"model":"claude-opus-5-6","message":"Go on"}"#), r#"{"model":"Opus 5.6","task":"Go on"}"#);
        // The model of the one that begins it is not said to be asked for.
        assert_eq!(asked_for(r#"{"model":"inherit","subagent_type":""}"#), "{}");
        assert_eq!((model_called("gpt-9"), model_called(""), model_called("ğ")), ("gpt-9".to_owned(), String::new(), "ğ".to_owned()));
    }

    #[test]
    fn what_is_known_of_a_sub_agent_grows_and_only_its_step_says_it() {
        let mut step = J::obj().with("id", "a").with("verb", "agent");
        assert!(learns(&mut step, J::obj().with("type", "Explore").with("tokens", 10.0)));
        assert!(!learns(&mut step, J::obj().with("tokens", 10.0)) && !learns(&mut step, J::obj()));
        assert!(learns(&mut step, J::obj().with("tokens", 20.0)));
        assert_eq!(step.get(AGENT).unwrap().text(), r#"{"type":"Explore","tokens":20}"#);
        let mut other = J::obj().with("id", "b").with("verb", "run");
        assert!(!learns(&mut other, J::obj().with("tokens", 10.0)) && other.get(AGENT).is_none());
    }
}
