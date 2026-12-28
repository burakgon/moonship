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
    item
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
            on.then(|| told("agentId").unwrap_or_default())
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

/// The title of a step of `name` that ended.
pub(in crate::chat::drive) fn done(item: &J, name: &str, input: &J, folder: &str) -> String {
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
