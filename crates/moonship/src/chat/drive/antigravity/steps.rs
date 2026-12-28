//! Antigravity's steps, requests and answers in the chat's words, as the
//! server in its own program tells them (1.5.32). What is not known here is
//! told by its name, or not at all.

use crate::chat::diff;
use crate::chat::drive::claude::tools::learns;
use crate::chat::drive::claude::{iso_ms, shown_path};
use crate::chat::drive::{line, short, step as shown};
use crate::chat::failed::{Failed, Kind};
use crate::chat::js::J;
use crate::chat::ran::{ENDED, HERE};
use crate::chat::{path_of, pictures};
use std::path::Path;

static NONE: J = J::Null;

/// What `key` has, or nothing.
fn of<'a>(j: &'a J, key: &str) -> &'a J {
    j.get(key).unwrap_or(&NONE)
}

/// What a step is, without the words every name begins with.
pub fn kind(step: &J) -> &str {
    let kind = step.str("type").unwrap_or_default();
    kind.strip_prefix("CORTEX_STEP_TYPE_").unwrap_or(kind)
}

fn status(step: &J) -> &str {
    let status = step.str("status").unwrap_or_default();
    status.strip_prefix("CORTEX_STEP_STATUS_").unwrap_or(status)
}

/// When something of the step was, in milliseconds since 1970.
pub fn at(step: &J, what: &str) -> Option<f64> {
    of(step, "metadata").str(what).and_then(iso_ms)
}

/// Whether a person did not allow it.
fn denied(step: &J) -> bool {
    step.arr("completedInteractions").last().and_then(|asked| asked.get("response")?.get("permission")).is_some_and(|answer| !answer.flag("allow"))
}

/// How far a step is.
pub fn state(step: &J) -> &'static str {
    match status(step) {
        "DONE" | "CLEARED" => "done",
        "CANCELED" | "INTERRUPTED" => "stopped",
        "ERROR" | "INVALID" if denied(step) => "refused",
        "ERROR" | "INVALID" => "failed",
        _ => "doing",
    }
}

/// The tool a step is of, and what that was given.
fn tool(step: &J) -> &str {
    of(of(step, "metadata"), "toolCall").str("name").unwrap_or_default()
}

fn given(step: &J) -> J {
    let call = of(of(step, "metadata"), "toolCall");
    call.str("argumentsJson").and_then(J::parse_agent).or_else(|| of(step, "generic").get("args").cloned()).unwrap_or_default()
}

/// The address of the file at `path`.
fn address(path: &str) -> String {
    let mut uri = "file://".to_owned();
    for b in path.bytes() {
        match b {
            b'/' | b'-' | b'.' | b'_' | b'~' | b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => uri.push(char::from(b)),
            _ => uri += &format!("%{b:02X}"),
        }
    }
    uri
}

/// When a step began to run: not while it waited for a person's yes.
fn began(step: &J) -> Option<f64> {
    let ways = of(of(step, "metadata"), "internalMetadata").arr("statusTransitions");
    let ran = ways.iter().rev().find(|way| way.str("updatedStatus") == Some("CORTEX_STEP_STATUS_RUNNING"));
    ran.and_then(|way| way.str("timestamp")).and_then(iso_ms).or_else(|| at(step, "startedAt"))
}

/// A step of its own name, how far it is, and how long it took.
fn made(step: &J, verb: &str, titles: (&str, &str), what: &str) -> J {
    let mut item = shown(verb, titles, what, state(step));
    if let Some(ended) = at(step, "completedAt") {
        item.set(ENDED, ended);
        if let Some(began) = began(step) {
            item.set("ms", (ended - began).max(0.0));
        }
    }
    let why = of(step, "error");
    if let Some(why) = ["userErrorMessage", "shortError", "fullError"].iter().find_map(|key| why.str(key)).filter(|why| !why.is_empty() && item.str("state") == Some("failed")) {
        item.set("out", why);
    }
    item
}

/// Its words, after what it thought before them.
fn said(step: &J, id: &str) -> Vec<J> {
    let told = of(step, "plannerResponse");
    let words = ["modifiedResponse", "response"].iter().find_map(|key| told.str(key).filter(|words| !words.is_empty())).unwrap_or_default();
    let thinking = told.str("thinking").unwrap_or_default().trim_end();
    let open = state(step) == "doing";
    let mut all = Vec::new();
    if !thinking.is_empty() {
        let thought = J::obj().with("id", format!("{id}-t")).with("kind", "thought").with("text", thinking);
        let ms = told.str("thinkingDuration").and_then(|took| took.trim_end_matches('s').parse::<f64>().ok()).map(|s| (s * 1000.0).round());
        all.push(match ms {
            _ if open && words.is_empty() => thought.with("open", true),
            Some(ms) => thought.with("ms", ms),
            None => thought,
        });
    }
    if !words.trim().is_empty() {
        let text = J::obj().with("id", id).with("kind", "text").with("text", words);
        all.push(if open { text.with("open", true) } else { text });
    }
    all
}

/// What a command printed, without what is said before it for the model: how
/// long it took, and how it ended.
fn printed(full: &str) -> String {
    let ended = full.strip_prefix("Duration: ").and_then(|rest| rest.split_once('\n')).map_or(full, |(_, rest)| rest);
    let after = ended.strip_prefix("Command ").and_then(|rest| rest.split_once("\n\n")).map(|(_, rest)| rest);
    match after.unwrap_or(ended) {
        "No output from the command." => String::new(),
        rest => rest.strip_prefix("Command output:\n").unwrap_or(rest).replace("\r\n", "\n"),
    }
}

fn ran(step: &J, folder: &str) -> J {
    let run = of(step, "runCommand");
    let given = given(step);
    let command = run.str("commandLine").or_else(|| given.str("CommandLine")).unwrap_or_default();
    let mut item = made(step, "run", ("Running", "Ran"), command);
    item.set(HERE, run.str("cwd").or_else(|| given.str("Cwd")).unwrap_or_default());
    if let Some(short) = short(command, folder) {
        item.set("short", short);
    }
    let behind = of(step, "taskDetails");
    if item.str("out").is_none() && item.str("state") != Some("refused") {
        let full = of(run, "combinedOutput").str("full").map(printed);
        item.set("out", full.unwrap_or_else(|| behind.str("progress").unwrap_or_default().replace("\r\n", "\n")));
    }
    // One that was ended has no code of its own.
    if let Some(exit) = run.num("exitCode").filter(|exit| *exit >= 0.0) {
        item.set("exit", exit);
        if exit != 0.0 && item.str("state") == Some("done") {
            item.set("state", "failed");
        }
    }
    // It went on past its turn.
    if behind.str("movedToBackgroundAt").is_some() {
        item.set("background", true);
        item.set("began", began(step).or_else(|| at(step, "createdAt")).unwrap_or_default());
    }
    item
}

/// The edit a step makes, as it was made, or as its tool was told to.
fn diff_of(step: &J, shown: &str) -> String {
    let told = of(of(of(of(step, "codeAction"), "actionResult"), "edit"), "diff");
    let lines = of(told, "unifiedDiff").arr("lines");
    if !lines.is_empty() {
        // The whole file, or a piece of it, each line as it is kept, taken
        // or added.
        let side = |other: &str| {
            let lines: Vec<&str> = lines.iter().filter(|line| line.str("type") != Some(other)).map(|line| line.str("text").unwrap_or_default()).collect();
            lines.join("\n")
        };
        let (old, new) = (side("UNIFIED_DIFF_LINE_TYPE_INSERT"), side("UNIFIED_DIFF_LINE_TYPE_DELETE"));
        let before = told.num("startLine").unwrap_or(0.0).max(0.0) as usize;
        return diff::unified_after(before, shown, Some(old.as_str()).filter(|old| !old.is_empty()), &new);
    }
    let given = given(step);
    if let Some(content) = given.str("Content") {
        let there = std::fs::read_to_string(given.str("Path").map(path_of).unwrap_or_default()).ok();
        return diff::unified(shown, there.as_deref(), content);
    }
    let edits = given.get("Edits").map(|edits| edits.as_str().and_then(J::parse_agent).unwrap_or_else(|| edits.clone())).unwrap_or_else(|| J::Arr(vec![given.clone()]));
    let change = |edit: &J| Some(diff::unified(shown, Some(edit.str("Target")?), edit.str("Replacement")?));
    edits.as_arr().iter().filter_map(change).collect()
}

fn changed(step: &J, folder: &str) -> J {
    let action = of(step, "codeAction");
    let (spec, edit) = (of(action, "actionSpec"), of(of(action, "actionResult"), "edit"));
    let uri = |place: &J| place.str("absoluteUri").map(path_of);
    let place = uri(edit).or_else(|| uri(of(of(spec, "createFile"), "path"))).or_else(|| uri(of(of(spec, "command"), "file"))).or_else(|| uri(of(of(spec, "deleteFile"), "path"))).or_else(|| given(step).str("Path").map(path_of));
    let place = place.unwrap_or_default();
    // What it writes for a person to read is in a folder of its own, whose
    // long name says nothing.
    let own = if action.flag("isArtifactFile") { Path::new(&place).file_name().and_then(|name| name.to_str()) } else { None };
    let what = own.map_or_else(|| shown_path(&place, folder), str::to_owned);
    let titles = if spec.get("deleteFile").is_some() {
        ("Deleting", "Deleted")
    } else if edit.flag("createFile") || spec.get("createFile").is_some() || tool(step) == "write_file" {
        ("Writing", "Wrote")
    } else {
        ("Editing", "Edited")
    };
    let mut item = made(step, "edit", titles, &what);
    if item.str("state") == Some("done") {
        let diff = diff_of(step, &what);
        let (add, del) = crate::chat::diff::counts(&diff);
        item.set("add", add);
        item.set("del", del);
        item.set("diff", diff);
    }
    item
}

/// Gives a step the pictures its tool gave, each as `{mimeType, inlineData}`,
/// or where one is.
fn picture(item: &mut J, media: &[J], until: Option<f64>) {
    let data = |one: &J| one.str("inlineData").or_else(|| one.str("base64Data")).map(|data| J::obj().with("type", "image").with("data", data));
    let here: Vec<J> = media.iter().filter_map(data).collect();
    if !here.is_empty() {
        return pictures::give(item, Some(&J::Arr(here)), None);
    }
    // By their address, `file:///…` or a path, as its transcript and its
    // server write them (`mime_type` or `mimeType`: the bytes say what each
    // is). One alone is what the agent saw then; more are each a file.
    let paths: Vec<std::path::PathBuf> = media.iter().filter_map(|one| one.str("uri")).filter(|uri| uri.starts_with("file:///") || uri.starts_with('/')).map(|uri| std::path::PathBuf::from(path_of(uri))).collect();
    match paths.as_slice() {
        [] => {}
        [one] => pictures::file(item, one, until),
        more => pictures::files(item, more),
    }
}

fn viewed(step: &J, folder: &str) -> J {
    let view = of(step, "viewFile");
    let place = view.str("absolutePathUri").map(path_of).or_else(|| given(step).str("Path").map(path_of)).unwrap_or_default();
    let media = view.get("mediaData").map(std::slice::from_ref).unwrap_or_default();
    let looks = media.first().and_then(|one| one.str("mimeType")).is_some_and(|kind| kind.starts_with("image/"));
    let mut item = made(step, "read", if looks { ("Looking at", "Looked at") } else { ("Reading", "Read") }, &shown_path(&place, folder));
    if looks {
        picture(&mut item, media, at(step, "completedAt"));
    }
    item
}

/// A tool this knows by its name only.
fn called(step: &J) -> Option<J> {
    let mcp = of(step, "mcpTool");
    let result = of(of(step, "generic"), "result");
    let draws = of(result, "stepRenderInfo");
    let name = Some(tool(step)).filter(|name| !name.is_empty()).or_else(|| of(mcp, "toolCall").str("name"))?;
    // What its own program does not show is nothing to see.
    if draws.flag("hidden") && state(step) != "failed" {
        return None;
    }
    let given = given(step);
    let what = match (mcp.str("serverName"), given.str("toolSummary").filter(|said| !said.is_empty())) {
        (Some(server), _) if !server.is_empty() => format!("{server} · {name}"),
        (_, Some(said)) => line(said).to_owned(),
        _ => name.replace('_', " "),
    };
    let mut item = made(step, "tool", ("Calling", "Called"), &what);
    if item.str("out").is_none()
        && let Some(out) = mcp.str("resultString").or_else(|| result.str("result")).filter(|out| !out.is_empty())
    {
        item.set("out", out);
    }
    crate::chat::given::takes(&mut item, &given);
    if mcp.flag("userRejected") {
        item.set("state", "refused");
    }
    let media = [mcp.arr("images"), mcp.arr("media"), result.arr("media")].into_iter().find(|media| !media.is_empty()).unwrap_or_default();
    picture(&mut item, media, at(step, "completedAt"));
    Some(item)
}

/// A sub-agent it asked to do something.
fn asked(step: &J) -> J {
    let given = given(step);
    let first = of(step, "invokeSubagent").arr("subagents").first();
    let words = first.and_then(|one| one.str("initialPrompt")).or_else(|| given.str("Prompt")).unwrap_or_default();
    let mut item = made(step, "agent", ("Asking a sub-agent", "Asked a sub-agent"), line(words));
    let kind = first.and_then(|one| one.str("role").filter(|role| !role.is_empty()).or_else(|| one.str("typeName")));
    let known = [("type", kind), ("task", Some(words.trim()))];
    let known = known.into_iter().filter_map(|(key, said)| Some((key, said.filter(|said| !said.is_empty())?)));
    learns(&mut item, known.fold(J::obj(), |agent, (key, said)| agent.with(key, said)));
    item
}

/// The sub-agents a step began: the conversation of each, and what it is for.
pub fn kin(step: &J) -> Vec<(String, String)> {
    let begun = of(step, "invokeSubagent");
    let role = |n: usize| begun.arr("subagents").get(n).and_then(|one| one.str("role").filter(|role| !role.is_empty()).or_else(|| one.str("typeName"))).unwrap_or("it has no name").to_owned();
    begun.arr("results").iter().enumerate().filter_map(|(n, result)| Some((result.str("conversationId").filter(|id| !id.is_empty())?.to_owned(), role(n)))).collect()
}

/// What a sub-agent says to it. The end of a command in the background is
/// told by its own step.
fn heard(step: &J) -> Option<J> {
    let message = of(step, "systemMessage");
    let (draws, told) = (of(message, "renderInfo"), of(message, "agentMessage"));
    if message.str("eventType") != Some("agent_message") || draws.flag("hidden") || told.flag("hideFromUser") {
        return None;
    }
    let title = draws.str("title").unwrap_or_default();
    let from = title.strip_prefix("Message from ").unwrap_or(title);
    let from = from.rsplit_once(" (").map_or(from, |(name, _)| name);
    Some(shown("agent", ("Heard from a sub-agent", "Heard from a sub-agent"), from, "done").with("out", told.str("content").unwrap_or_default()))
}

/// What it means to do, as it writes that down.
fn plan(step: &J) -> Option<J> {
    let given = given(step);
    let steps = given.get("steps")?;
    let steps = steps.as_str().and_then(J::parse_agent).unwrap_or_else(|| steps.clone());
    let state = |step: &J| match step.str("status") {
        Some("done" | "completed") => "done",
        Some("in_progress") => "doing",
        _ => "next",
    };
    let steps: Vec<J> = steps.as_arr().iter().map(|step| J::obj().with("text", step.str("title").unwrap_or_default()).with("state", state(step))).collect();
    (!steps.is_empty()).then(|| J::obj().with("kind", "plan").with("steps", J::Arr(steps)))
}

/// Why it failed, if a person is to know.
fn trouble(step: &J) -> Option<J> {
    let told = of(step, "errorMessage");
    let why = of(told, "error");
    let words = ["userErrorMessage", "shortError"].iter().find_map(|key| why.str(key).filter(|words| !words.is_empty()))?;
    // Antigravity writes a sentence for the person, and what went wrong
    // underneath apart from it.
    let failed = || Failed::new(Kind::Other, crate::chat::failed::quoted(words)).saying(why.str("fullError").unwrap_or_default());
    told.flag("shouldShowUser").then(|| failed().on(J::obj()))
}

/// The chat's items for one of Antigravity's steps, which is called `id`
/// here: none for what a chat does not show. What a person said is `user`'s.
pub fn items(step: &J, id: &str, folder: &str) -> Vec<J> {
    let words = |of_: &str, key: &str| of(step, of_).str(key).unwrap_or_default().to_owned();
    let place = |of_: &str, key: &str| shown_path(&path_of(&words(of_, key)), folder);
    let item = match (kind(step), tool(step)) {
        ("PLANNER_RESPONSE", _) => return said(step, id),
        ("USER_INPUT" | "ASK_QUESTION", _) | (_, "ask_question") => None,
        ("RUN_COMMAND", _) | ("GENERIC", "run_command") => Some(ran(step, folder)),
        ("CODE_ACTION", _) | ("GENERIC", "write_file" | "edit_file") => Some(changed(step, folder)),
        ("VIEW_FILE", _) | ("GENERIC", "read_file") => Some(viewed(step, folder)),
        ("INVOKE_SUBAGENT", _) | ("GENERIC", "invoke_subagent") => Some(asked(step)),
        ("GENERIC", "update_steps") => plan(step),
        ("GENERIC", "send_message") => Some(made(step, "agent", ("Telling a sub-agent", "Told a sub-agent"), line(given(step).str("Message").unwrap_or_default()))),
        ("SEARCH_WEB", _) | ("GENERIC", "search_web") => {
            let given = given(step);
            let query = Some(words("searchWeb", "query")).filter(|q| !q.is_empty()).unwrap_or_else(|| ["Query", "query"].iter().find_map(|key| given.str(key)).unwrap_or_default().to_owned());
            Some(made(step, "fetch", ("Searching the web", "Searched the web"), &query))
        }
        ("READ_URL_CONTENT", _) => Some(made(step, "fetch", ("Opening", "Opened"), &words("readUrlContent", "url"))),
        ("LIST_DIRECTORY", _) => Some(made(step, "search", ("Listing", "Listed"), &place("listDirectory", "directoryPathUri"))),
        ("GREP_SEARCH", _) => Some(made(step, "search", ("Searching", "Searched"), &words("grepSearch", "query"))),
        ("FIND", _) => Some(made(step, "search", ("Searching", "Searched"), &words("find", "pattern"))),
        // As its program names the tool in a step of its own (0.31).
        ("GENERIC", "generate_image") => {
            let mut item = made(step, "tool", ("Making a picture", "Made a picture"), line(given(step).str("Prompt").unwrap_or_default()));
            let media = of(of(step, "generic"), "result").arr("media");
            picture(&mut item, media, at(step, "completedAt"));
            Some(item)
        }
        ("GENERATE_IMAGE", _) => {
            let mut item = made(step, "tool", ("Making a picture", "Made a picture"), line(&words("generateImage", "prompt")));
            let image = of(step, "generateImage");
            picture(&mut item, image.get("generatedMedia").or_else(|| image.get("generatedImage")).map(std::slice::from_ref).unwrap_or_default(), None);
            Some(item)
        }
        ("NOTIFY_USER", _) => Some(J::obj().with("kind", "text").with("text", words("notifyUser", "notificationContent"))),
        ("SYSTEM_MESSAGE", _) => heard(step),
        ("CHECKPOINT", _) if state(step) == "done" => Some(J::obj().with("kind", "note").with("tone", "plain").with("text", "The conversation was compacted.").with("of", "compact")),
        ("ERROR_MESSAGE", _) => trouble(step),
        ("MCP_TOOL" | "GENERIC", _) => called(step),
        _ => None,
    };
    let Some(J::Obj(mut members)) = item else { return Vec::new() };
    members.insert(0, ("id".to_owned(), J::from(id)));
    vec![J::Obj(members)]
}

/// The command of Antigravity's a message begins with, as it would be typed.
fn command(item: &J) -> Option<String> {
    Some(format!("/{}", item.get("item")?.get("slashCommand")?.get("info")?.str("name")?))
}

/// What a person said, as an item of theirs that has no `id` yet.
pub fn user(step: &J) -> J {
    let input = of(step, "userInput");
    let parts: Vec<Option<String>> = input.arr("items").iter().map(|item| item.str("text").map(str::to_owned).or_else(|| command(item))).collect();
    // What points at something, as a file, is in the words it shows.
    let whole: Option<String> = parts.into_iter().collect();
    let text = whole.filter(|words| !words.is_empty()).or_else(|| input.str("userResponse").map(str::to_owned)).unwrap_or_default();
    let files = input.arr("media").iter().map(|media| {
        let facts = of(media, "intrinsicMetadata");
        let place = media.str("uri").map(path_of).unwrap_or_default();
        let name = media.str("displayName").filter(|name| !name.is_empty()).or_else(|| place.rsplit('/').next().filter(|name| !name.is_empty())).unwrap_or("Picture");
        let size = facts.str("sizeBytes").and_then(|n| n.parse::<f64>().ok()).or_else(|| facts.num("sizeBytes")).unwrap_or(0.0);
        let mut file = J::obj().with("name", name).with("type", media.str("mimeType").unwrap_or_default()).with("bytes", size).with("path", place.as_str());
        if let Some(facts) = pictures::of_file(Path::new(&place)) {
            file.set("type", facts.kind);
            file.set("w", u64::from(facts.width));
            file.set("h", u64::from(facts.height));
        }
        file
    });
    J::obj().with("kind", "user").with("text", text.trim()).with("files", J::Arr(files.collect())).with("state", "sent")
}

/// Whether a step is a person's word to compact the conversation.
pub fn compacts(step: &J) -> bool {
    of(step, "userInput").arr("items").first().and_then(command).as_deref() == Some("/compact")
}

/// What is sent for a message's words and files: pictures as such, others
/// by where they are. `command` is the server's own the words begin with.
pub fn message(text: &str, files: &[J], command: Option<&J>) -> J {
    // A picture given whole Antigravity reads by its address; every other
    // file goes by its path in the words.
    let picture = |file: &&J| crate::chat::drive::whole(file);
    let mut words = text.to_owned();
    for file in files.iter().filter(|file| !picture(file)) {
        words += &crate::chat::drive::path_words(file);
    }
    let mut items = Vec::new();
    if let Some(info) = command {
        items.push(J::obj().with("item", J::obj().with("slashCommand", J::obj().with("info", info.clone()))));
        words = words.trim_start().split_once(char::is_whitespace).map_or_else(String::new, |(_, rest)| format!(" {}", rest.trim()));
    }
    if !words.trim().is_empty() {
        items.push(J::obj().with("text", if command.is_some() { &words } else { words.trim() }));
    }
    let media: Vec<J> = files
        .iter()
        .filter(picture)
        .map(|file| J::obj().with("mimeType", file.str("type").unwrap_or_default()).with("displayName", file.str("name").unwrap_or_default()).with("uri", address(file.str("path").unwrap_or_default())))
        .collect();
    let sent = J::obj().with("items", J::Arr(items));
    if media.is_empty() { sent } else { sent.with("media", J::Arr(media)) }
}

/// What a yes may allow from then on: a rule, as Antigravity writes it, and
/// what that is about.
fn rule(permission: &J) -> Option<(String, String)> {
    let only = permission.arr("approvalScopeFilter");
    let about = permission.str("suggestedPersistPattern").filter(|about| !about.trim().is_empty())?;
    let may = permission.str("persistSuggestionType") == Some("PERSIST_SUGGESTION_TYPE_SUGGESTED") && (only.is_empty() || only.iter().any(|scope| scope.as_str() == Some("PERMISSION_SCOPE_CONVERSATION")));
    may.then(|| (format!("{}({about})", of(permission, "resource").str("action").unwrap_or_default()), about.to_owned()))
}

/// The card for what a step `asks`, called `key`. None for what only its own
/// program can answer.
pub fn card(step: &J, asks: &J, key: &str, id: &str, folder: &str) -> Option<J> {
    let card = J::obj().with("id", key).with("kind", "ask").with("state", "open");
    let choice = |id: &str, name: &str| J::obj().with("id", id).with("name", name);
    if let Some(asked) = asks.get("askQuestion").map(|asks| asks.arr("questions")).filter(|asked| !asked.is_empty()) {
        let choices = |question: &J| question.arr("options").iter().map(|o| choice(&format!("choice-{}", o.str("id").unwrap_or_default()), o.str("text").unwrap_or_default())).collect::<Vec<_>>();
        let question = |(n, q): (usize, &J)| {
            let question = J::obj().with("id", format!("q{}", n + 1)).with("title", q.str("question").unwrap_or_default()).with("own", true).with("choices", J::Arr(choices(q)));
            if q.flag("isMultiSelect") { question.with("many", true) } else { question }
        };
        let questions: Vec<J> = asked.iter().enumerate().map(question).collect();
        return Some(card.with("of", "choose").with("title", questions[0].str("title").unwrap_or("A question")).with("questions", J::Arr(questions)));
    }
    let permission = asks.get("permission")?;
    let resource = of(permission, "resource");
    let target = resource.str("target").unwrap_or_default();
    let mut card = card.with("of", "allow").with("step", id);
    match resource.str("action")? {
        "command" => {
            card.set("title", "Run this command?");
            card.set("code", target);
        }
        "write_file" => {
            card.set("title", "Make these edits?");
            let what = shown_path(&path_of(target), folder);
            let diff = diff_of(step, &what);
            card.set("what", what);
            if diff.is_empty() {
                card.set("partial", crate::chat::drive::PARTIAL);
            } else {
                card.set("code", diff.as_str());
                card.set("diff", diff);
            }
        }
        "read_url" => {
            card.set("title", "Fetch this page?");
            card.set("what", target);
        }
        "mcp" => {
            card.set("title", "Use this tool?");
            card.set("what", target);
            let given = given(step);
            if !given.members().is_empty() {
                card.set("code", given.pretty());
            }
        }
        "read_file" => {
            let what = shown_path(&path_of(target), folder);
            card.set("title", format!("Allow access to {what}?"));
            card.set("what", what);
        }
        _ => return None,
    }
    let why: Vec<&str> = ["reason", "actionDescription"].iter().filter_map(|key| permission.str(key)).map(str::trim).filter(|why| !why.is_empty()).collect();
    if !why.is_empty() {
        card.set("why", why.join("\n"));
    }
    let mut choices = vec![choice("allow", "Allow").with("main", true)];
    if let Some((_, about)) = rule(permission) {
        let name = if about.chars().count() > 40 { "Always allow this in this chat".to_owned() } else { format!("Always allow {about} in this chat") };
        choices.push(choice("always", &name).with("about", about).with("standing", true));
    }
    choices.push(choice("deny", "Don’t Allow").with("no", true));
    Some(card.with("choices", J::Arr(choices)))
}

/// What Antigravity is told for a person's answer to what it `asks`.
pub fn reply(asks: &J, answer: &J) -> J {
    if let Some(asked) = asks.get("askQuestion") {
        let said = |(n, question): (usize, &J)| {
            let values: Vec<&str> = of(answer, "answers").arr(&format!("q{}", n + 1)).iter().filter_map(J::as_str).collect();
            let offered = |value: &&str| value.strip_prefix("choice-").filter(|id| question.arr("options").iter().any(|o| o.str("id") == Some(id))).map(str::to_owned);
            let chosen: Vec<J> = values.iter().filter_map(offered).map(J::from).collect();
            let own: Vec<&str> = values.iter().filter(|value| offered(value).is_none()).copied().collect();
            let mut entry = question.clone();
            if chosen.is_empty() && own.is_empty() {
                entry.set("skipped", true);
            }
            if !chosen.is_empty() {
                entry.set("selectedOptionIds", J::Arr(chosen));
            }
            if !own.is_empty() {
                entry.set("writeInResponse", own.join(", "));
            }
            entry
        };
        return J::obj().with("askQuestion", J::obj().with("responses", J::Arr(asked.arr("questions").iter().enumerate().map(said).collect())));
    }
    let given = J::obj().with("allow", true);
    let words = answer.str("words").map(str::trim).filter(|words| !words.is_empty());
    let told = match (answer.str("choice"), rule(of(asks, "permission")), words) {
        // Without its scope the rule would count for this once.
        (Some("always"), Some((rule, _)), _) => given.with("scope", "PERMISSION_SCOPE_CONVERSATION").with("persistGrants", J::obj().with("allow", J::Arr(vec![J::from(rule)]))),
        (Some("allow"), ..) => given.with("scope", "PERMISSION_SCOPE_ONCE"),
        // What nobody offered is a no.
        (.., Some(words)) => J::obj().with("allow", false).with("userDenyInstruction", words),
        _ => J::obj().with("allow", false),
    };
    J::obj().with("permission", told)
}

/// What was answered in the Terminal, as a card says it.
pub fn settled(response: &J) -> J {
    let by = J::obj().with("by", "Terminal");
    if let Some(asked) = response.get("askQuestion") {
        let mut answers = J::obj();
        for (n, entry) in asked.arr("responses").iter().enumerate() {
            let mut said: Vec<J> = entry.arr("selectedOptionIds").iter().filter_map(J::as_str).map(|id| J::from(format!("choice-{id}"))).collect();
            said.extend(entry.str("writeInResponse").filter(|own| !own.is_empty()).map(J::from));
            answers.set(&format!("q{}", n + 1), J::Arr(said));
        }
        return by.with("answers", answers);
    }
    match response.get("permission") {
        Some(told) if !told.flag("allow") => by.with("choice", "deny"),
        Some(told) if told.get("persistGrants").is_some() && told.str("scope") != Some("PERMISSION_SCOPE_GLOBAL") => by.with("choice", "always"),
        Some(_) => by.with("choice", "allow"),
        None => by,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(kind: &str, status: &str, more: &str) -> J {
        let mut step = J::parse(&format!("{{{more}}}")).expect(more);
        step.set("type", format!("CORTEX_STEP_TYPE_{kind}"));
        step.set("status", format!("CORTEX_STEP_STATUS_{status}"));
        let mut about = of(&step, "metadata").clone();
        if about == J::Null {
            about = J::obj();
        }
        for (key, at) in [("createdAt", "00.500"), ("startedAt", "01"), ("completedAt", "03.250")] {
            about.set(key, format!("2026-12-17T13:00:{at}Z"));
        }
        step.with("metadata", about)
    }

    /// The first of a step's items, as a line: what it says, how far it is
    /// and what came out of it.
    fn said(kind: &str, status: &str, more: &str) -> String {
        let items = items(&step(kind, status, more), "s1", "/w/orbit");
        let Some(item) = items.first() else { return String::new() };
        let words = ["title", "what", "text", "state", "out", "tone", "more"].iter().filter_map(|key| item.str(key)).collect::<Vec<_>>();
        words.join(" | ")
    }

    #[test]
    fn what_a_step_did_is_told_in_the_chat_s_words() {
        let tool = |name: &str, given: &str| format!(r#""metadata":{{"toolCall":{{"name":"{name}","argumentsJson":{}}}}}"#, J::from(given).text());
        for (kind, status, more, wanted) in [
            ("VIEW_FILE", "DONE", r#""viewFile":{"absolutePathUri":"file:///w/orbit/my%20notes.txt"}"#.to_owned(), "Read | my notes.txt | done"),
            ("VIEW_FILE", "ERROR", r#""viewFile":{"absolutePathUri":"file:///w/x.txt"},"error":{"shortError":"file does not exist"}"#.into(), "Read | /w/x.txt | failed | file does not exist"),
            ("LIST_DIRECTORY", "DONE", r#""listDirectory":{"directoryPathUri":"file:///w/orbit/src"}"#.into(), "Listed | src | done"),
            ("GREP_SEARCH", "RUNNING", r#""grepSearch":{"query":"fn main"}"#.into(), "Searching | fn main | doing"),
            ("FIND", "DONE", r#""find":{"pattern":"*.rs"}"#.into(), "Searched | *.rs | done"),
            ("SEARCH_WEB", "DONE", r#""searchWeb":{"query":"rust 2027"}"#.into(), "Searched the web | rust 2027 | done"),
            ("READ_URL_CONTENT", "DONE", r#""readUrlContent":{"url":"https://example.com/"}"#.into(), "Opened | https://example.com/ | done"),
            ("NOTIFY_USER", "DONE", r#""notifyUser":{"notificationContent":"It is **ready**."}"#.into(), "It is **ready**."),
            ("CHECKPOINT", "GENERATING", String::new(), ""),
            ("CHECKPOINT", "DONE", String::new(), "The conversation was compacted. | plain"),
            ("ERROR_MESSAGE", "DONE", r#""errorMessage":{"shouldShowUser":true,"error":{"userErrorMessage":"No quota is left.","fullError":"HTTP 429"}}"#.into(), "No quota is left. | bad | HTTP 429"),
            ("ERROR_MESSAGE", "DONE", r#""errorMessage":{"error":{"shortError":"tried again"}}"#.into(), ""),
            // How a command ended is for the model; what it printed is not.
            ("RUN_COMMAND", "DONE", r#""runCommand":{"commandLine":"make","exitCode":2,"combinedOutput":{"full":"Command exited with code 2.\n\nCommand output:\nno rule\r\n"}}"#.into(), "Ran | make | failed | no rule\n"),
            ("RUN_COMMAND", "DONE", r#""runCommand":{"commandLine":"true","exitCode":0,"combinedOutput":{"full":"Duration: 12s\nCommand exited with code 0.\n\nNo output from the command."}}"#.into(), "Ran | true | done | "),
            ("RUN_COMMAND", "CANCELED", r#""runCommand":{"commandLine":"make","exitCode":-1,"combinedOutput":{"full":"Command was terminated by signal or canceled.\n\nCommand output:\nhalf\r\n"}}"#.into(), "Ran | make | stopped | half\n"),
            ("RUN_COMMAND", "RUNNING", r#""runCommand":{"commandLine":"make","combinedOutput":{"full":"Command output is not said so\n"}}"#.into(), "Running | make | doing | Command output is not said so\n"),
            // What nobody is to see is not told, and a tool by its name.
            ("GENERIC", "DONE", tool("manage_task", "{}") + r#","generic":{"result":{"result":"OK","stepRenderInfo":{"hidden":true}}}"#, ""),
            ("GENERIC", "DONE", tool("manage_task", r#"{"toolSummary":"Look at the task"}"#) + r#","generic":{"result":{"result":"It runs."}}"#, "Called | Look at the task | done | It runs."),
            ("GENERIC", "DONE", tool("send_message", r#"{"Message":"Go on\nthen"}"#), "Told a sub-agent | Go on | done"),
            ("MCP_TOOL", "DONE", r#""mcpTool":{"serverName":"linear","toolCall":{"name":"list_issues"},"resultString":"3 issues"}"#.into(), "Called | linear · list_issues | done | 3 issues"),
            ("MCP_TOOL", "ERROR", r#""mcpTool":{"serverName":"linear","toolCall":{"name":"list_issues"},"userRejected":true}"#.into(), "Called | linear · list_issues | refused"),
            ("INVOKE_SUBAGENT", "DONE", r#""invokeSubagent":{"subagents":[{"role":"Reader","initialPrompt":"Read it all\nand say"}]}"#.into(), "Asked a sub-agent | Read it all | done"),
            ("SYSTEM_MESSAGE", "DONE", r#""systemMessage":{"eventType":"agent_message","renderInfo":{"title":"Message from Reader (self)"},"agentMessage":{"content":"All read."}}"#.into(), "Heard from a sub-agent | Reader | done | All read."),
            ("SYSTEM_MESSAGE", "DONE", r#""systemMessage":{"eventType":"task_notification","message":"task-30 ended"}"#.into(), ""),
            ("NOBODY_KNOWS_YET", "DONE", String::new(), ""),
        ] {
            assert_eq!(said(kind, status, &more), wanted, "{kind} {more}");
        }
    }

    #[test]
    fn a_sub_agents_step_says_what_it_was_given_and_what_it_was_begun_as() {
        let of = |more: &str| items(&step("INVOKE_SUBAGENT", "RUNNING", more), "s1", "/w/orbit").remove(0).get("agent").map(J::text);
        assert_eq!(of(r#""invokeSubagent":{"subagents":[{"role":"Reader","typeName":"research","initialPrompt":"Read it all\nand say"}]}"#).as_deref(), Some(r#"{"type":"Reader","task":"Read it all\nand say"}"#));
        assert_eq!(of(r#""invokeSubagent":{"subagents":[{"typeName":"research"}]}"#).as_deref(), Some(r#"{"type":"research"}"#));
        assert_eq!(of(r#""invokeSubagent":{}"#), None);
    }

    /// For the chat's own program: a window is not told of either.
    #[test]
    fn a_command_says_where_it_ran_and_when_it_ended() {
        let of = |more: &str| items(&step("RUN_COMMAND", "DONE", more), "s1", "/w/orbit").remove(0);
        let ran = of(r#""runCommand":{"commandLine":"npm test","cwd":"/w/orbit/web","exitCode":0}"#);
        assert_eq!((ran.str(HERE), ran.num(ENDED), ran.num("ms")), (Some("/w/orbit/web"), Some(1_797_512_403_250.0), Some(2250.0)));
        // One that names no folder ran in the chat's.
        assert_eq!(of(r#""runCommand":{"commandLine":"npm test","exitCode":0}"#).str(HERE), Some(""));
        let asked = of(r#""runCommand":{"exitCode":0},"metadata":{"toolCall":{"name":"run_command","argumentsJson":"{\"CommandLine\":\"npm test\",\"Cwd\":\"/w/orbit/api\"}"}}"#);
        assert_eq!((asked.str("what"), asked.str(HERE)), (Some("npm test"), Some("/w/orbit/api")));
        // Nothing but a command has a folder.
        assert_eq!(items(&step("GREP_SEARCH", "DONE", r#""grepSearch":{"query":"a"}"#), "s1", "/w/orbit").remove(0).str(HERE), None);
    }

    #[test]
    fn an_edit_shows_three_lines_around_what_it_changed_and_what_it_wrote_for_a_person_by_its_name() {
        let line = |kind: &str, text: &str| format!(r#"{{"type":"UNIFIED_DIFF_LINE_TYPE_{kind}","text":"{text}"}}"#);
        let mut lines: Vec<String> = (1..=9).map(|n| line("UNCHANGED", &format!("line {n}"))).collect();
        lines.splice(5..6, [line("DELETE", "line 6"), line("INSERT", "line six")]);
        lines.push(line("UNCHANGED", ""));
        let edit = |place: &str, lines: &[String], more: &str| {
            let action = format!(r#""codeAction":{{"actionSpec":{{{more}}},"actionResult":{{"edit":{{"absoluteUri":"{place}","diff":{{"unifiedDiff":{{"lines":[{}]}}}}}}}},"isArtifactFile":{}}}"#, lines.join(","), place.contains("brain"));
            items(&step("CODE_ACTION", "DONE", &action), "s1", "/w/orbit").remove(0)
        };
        let item = edit("file:///w/orbit/notes.txt", &lines, "");
        assert_eq!((item.str("title"), item.num("add"), item.num("del"), item.num("ms")), (Some("Edited"), Some(1.0), Some(1.0), Some(2250.0)));
        assert_eq!(item.str("diff"), Some("--- a/notes.txt\n+++ b/notes.txt\n@@ -3,7 +3,7 @@\n line 3\n line 4\n line 5\n-line 6\n+line six\n line 7\n line 8\n line 9\n"));
        let item = edit("file:///w/orbit/q.sql", &[line("DELETE", "-- DROP TABLE x;"), line("INSERT", "++i;")], "");
        assert_eq!((item.num("add"), item.num("del")), (Some(1.0), Some(1.0)));
        let item = edit("file:///home/me/.gemini/brain/1/plan.md", &[line("INSERT", "1. Do it"), line("INSERT", "")], r#""createFile":{}"#);
        assert_eq!((item.str("title"), item.str("what"), item.str("diff")), (Some("Wrote"), Some("plan.md"), Some("--- /dev/null\n+++ b/plan.md\n@@ -0,0 +1,1 @@\n+1. Do it\n")));
    }

    #[test]
    fn a_yes_may_stand_only_where_antigravity_lets_it_stand_in_this_conversation() {
        let asks = |more: &str| J::parse(&format!(r#"{{"permission":{{"resource":{{"action":"command","target":"git push"}}{more}}}}}"#)).unwrap();
        let offered = |asks: &J| {
            let card = card(&step("GENERIC", "WAITING", ""), asks, "ask-1", "s1", "/w").unwrap();
            card.arr("choices").iter().map(|c| c.str("name").unwrap_or_default().to_owned()).collect::<Vec<_>>().join(", ")
        };
        let may = r#","persistSuggestionType":"PERSIST_SUGGESTION_TYPE_SUGGESTED","suggestedPersistPattern":"git push""#;
        assert_eq!(offered(&asks("")), "Allow, Don’t Allow");
        assert_eq!(offered(&asks(may)), "Allow, Always allow git push in this chat, Don’t Allow");
        assert_eq!(offered(&asks(&format!(r#"{may},"approvalScopeFilter":["PERMISSION_SCOPE_ONCE"]"#))), "Allow, Don’t Allow");
        let always = J::obj().with("choice", "always");
        assert_eq!(reply(&asks(may), &always).text(), r#"{"permission":{"allow":true,"scope":"PERMISSION_SCOPE_CONVERSATION","persistGrants":{"allow":["command(git push)"]}}}"#);
        // What was not offered is no yes.
        assert_eq!(reply(&asks(""), &always).text(), r#"{"permission":{"allow":false}}"#);
        assert_eq!(reply(&asks(may), &J::obj().with("choice", "else")).text(), r#"{"permission":{"allow":false}}"#);
        // What only its own program can answer is no card here.
        assert!(card(&step("GENERIC", "WAITING", ""), &J::parse(r#"{"openBrowserSetup":{}}"#).unwrap(), "ask-1", "s1", "/w").is_none());
    }

    #[test]
    fn a_message_goes_with_its_pictures_and_comes_back_as_it_was_said() {
        // A picture of at most 5 MB goes by its address, a larger one and
        // any other file by its path in the words.
        let dir = std::env::temp_dir().join(format!("ms-agy-message-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, kind: &str, size: u64| {
            let path = dir.join(name);
            std::fs::File::create(&path).unwrap().set_len(size).unwrap();
            J::obj().with("name", name).with("type", kind).with("path", path.display().to_string())
        };
        let files = [file("my shot.png", "image/png", 812), file("log.txt", "text/plain", 3), file("big.png", "image/png", 6 << 20)];
        let (at, uri) = (dir.display().to_string(), address(&dir.display().to_string()));
        let sent = message(" look here ", &files, None);
        assert_eq!(sent.text(), format!(r#"{{"items":[{{"text":"look here \n\n[Attached file: {at}/log.txt]\n\n[Attached file: {at}/big.png]\nbig.png, 6.0 MB, is given by its path."}}],"media":[{{"mimeType":"image/png","displayName":"my shot.png","uri":"{uri}/my%20shot.png"}}]}}"#));
        let _ = std::fs::remove_dir_all(&dir);
        let goal = J::obj().with("name", "goal");
        assert_eq!(message("/goal ten  tests", &[], Some(&goal)).text(), r#"{"items":[{"item":{"slashCommand":{"info":{"name":"goal"}}}},{"text":" ten  tests"}]}"#);
        let said = |input: &str| user(&step("USER_INPUT", "DONE", &format!(r#""userInput":{{{input}}}"#)));
        let back = said(r#""items":[{"item":{"slashCommand":{"info":{"name":"goal"}}}},{"text":" ten  tests"}]"#);
        assert_eq!(back.str("text"), Some("/goal ten  tests"));
        // A file pointed at with @ is in the words it shows.
        assert_eq!(said(r#""items":[{"text":"see "},{"item":{"file":{}}}],"userResponse":"see @notes.txt""#).str("text"), Some("see @notes.txt"));
        let pictured = said(r#""items":[{"text":"look"}],"media":[{"mimeType":"image/png","uri":"/nowhere/a%20b.png","intrinsicMetadata":{"sizeBytes":"812"}}]"#);
        let file = &pictured.arr("files")[0];
        assert_eq!((file.str("name"), file.num("bytes"), file.str("path")), (Some("a%20b.png"), Some(812.0), Some("/nowhere/a%20b.png")));
    }
}
