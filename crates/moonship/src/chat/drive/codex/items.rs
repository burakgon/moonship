//! Codex's items, requests and answers in the chat's words: the same for a
//! chat that runs a `codex app-server` of its own and for one that joins the
//! server a Codex in a Terminal speaks with (`codex-ts/`, Codex 0.178).

use crate::chat::beside;
use crate::chat::drive::claude::shown_path;
use crate::chat::drive::claude::tools::learns;
use crate::chat::drive::{PARTIAL, line, step};
use crate::chat::form;
use crate::chat::js::J;
use crate::chat::pictures;
use std::path::Path;

/// What an MCP server asks of the person (`chat::form`), and in the same form
/// Codex itself, whether a tool of one may run.
pub const SERVER_ASKS: &str = "mcpServer/elicitation/request";

/// A command as a person writes it. Codex gives the line its shell runs:
/// `/bin/zsh -lc 'cargo test'`.
pub fn bare(command: &str) -> String {
    let script = |words: Vec<String>| match <[String; 3]>::try_from(words) {
        Ok([shell, how, script]) if matches!(shell.rsplit('/').next(), Some("zsh" | "bash" | "sh" | "dash" | "fish")) && matches!(how.as_str(), "-lc" | "-c" | "-ic" | "-lic") => Some(script),
        _ => None,
    };
    crate::settings::words(command).and_then(script).unwrap_or_else(|| command.to_owned())
}

/// How a step ended, from its `status`.
fn state(item: &J, done: bool) -> &'static str {
    match item.str("status") {
        Some("failed") if done => "failed",
        Some("declined") if done => "refused",
        _ if done => "done",
        _ => "doing",
    }
}

/// Adds to `all` what it has not.
fn once(all: &mut Vec<String>, one: String) {
    if !one.is_empty() && !all.contains(&one) {
        all.push(one);
    }
}

/// A command: one that only looks, as Codex reads it, by what it looks at.
fn ran(item: &J, done: bool, folder: &str) -> J {
    let command = bare(item.str("command").unwrap_or_default());
    let actions = item.arr("commandActions");
    let kinds = |kind: &str| actions.iter().any(|a| a.str("type") == Some(kind));
    let looks = !actions.is_empty() && actions.iter().all(|a| matches!(a.str("type"), Some("read" | "listFiles" | "search"))) && item.str("source") != Some("userShell");
    let (mut read, mut sought) = (Vec::new(), Vec::new());
    for action in actions.iter().filter(|_| looks) {
        let path = action.str("path").filter(|p| !p.is_empty()).map(|p| shown_path(p, folder));
        match (action.str("type"), action.str("query").filter(|q| !q.is_empty())) {
            (Some("read"), _) => once(&mut read, path.or_else(|| action.str("name").map(str::to_owned)).unwrap_or_default()),
            (Some("search"), Some(query)) => once(&mut sought, path.map_or_else(|| query.to_owned(), |path| format!("{query} in {path}"))),
            _ => once(&mut sought, path.unwrap_or_default()),
        }
    }
    let (out, exit) = (item.str("aggregatedOutput").unwrap_or_default(), item.num("exitCode"));
    let mut state = state(item, done);
    // A search that finds nothing says so with its exit code.
    if state == "failed" && looks && exit == Some(1.0) && out.trim().is_empty() {
        state = "done";
    }
    let mut step = if kinds("search") && looks && !sought.is_empty() {
        step("search", ("Searching", "Searched"), &sought.join(", "), state)
    } else if !read.is_empty() {
        step("read", ("Reading", "Read"), &read.join(", "), state)
    } else if looks {
        step("search", ("Listing", "Listed"), if sought.is_empty() { &command } else { sought[0].as_str() }, state)
    } else if item.str("source") == Some("userShell") {
        // A line the person ran with ! (0.29).
        step("run", ("Running", "You ran"), &command, state).with("by", "you")
    } else if state == "refused" {
        // Codex did not run it: never "Ran".
        step("run", ("Running", "Not run"), &command, state)
    } else {
        step("run", ("Running", "Ran"), &command, state)
    };
    step.set("out", out);
    if step.str("verb") == Some("search") {
        step.set(crate::chat::found::SEEKS, J::obj().with("line", command.as_str()));
    }
    if let Some(cwd) = item.str("cwd") {
        step.set(crate::chat::ran::HERE, cwd);
    }
    if done {
        if let Some(code) = exit {
            step.set("exit", code);
        }
        if let Some(ms) = item.num("durationMs") {
            step.set("ms", ms);
        }
    }
    step
}

/// A change to files, as one diff. Codex gives a new or deleted file bare,
/// and a changed one without the lines that name it.
fn changed(item: &J, done: bool, folder: &str) -> J {
    let changes = item.arr("changes");
    let kind = |c: &J| c.get("kind").and_then(|k| k.str("type")).unwrap_or("update").to_owned();
    let (mut diff, mut add, mut del, mut paths) = (String::new(), 0u64, 0u64, Vec::new());
    for change in changes {
        let path = shown_path(change.str("path").unwrap_or_default(), folder);
        let body = change.str("diff").unwrap_or_default();
        let whole = |sign: char| body.lines().map(|line| format!("{sign}{line}\n")).collect::<String>();
        let lines = body.lines().count() as u64;
        match kind(change).as_str() {
            "add" => {
                diff += &format!("--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{lines} @@\n{}", whole('+'));
                add += lines;
            }
            "delete" => {
                diff += &format!("--- a/{path}\n+++ /dev/null\n@@ -1,{lines} +0,0 @@\n{}", whole('-'));
                del += lines;
            }
            _ => {
                let to = change.get("kind").and_then(|k| k.str("move_path")).map(|to| shown_path(to, folder));
                let body = to.as_ref().and_then(|_| body.rsplit_once("\n\nMoved to: ")).map_or(body, |(body, _)| body);
                diff += &format!("--- a/{path}\n+++ b/{}\n", to.as_deref().unwrap_or(&path));
                let (added, taken) = crate::chat::diff::counts(body);
                (add, del) = (add + added, del + taken);
                for line in body.lines() {
                    diff += line;
                    diff.push('\n');
                }
            }
        }
        once(&mut paths, path);
    }
    let all = |of: &str| !changes.is_empty() && changes.iter().all(|c| kind(c) == of);
    let titles = if all("add") {
        ("Writing", "Wrote")
    } else if all("delete") {
        ("Deleting", "Deleted")
    } else {
        ("Editing", "Edited")
    };
    let state = state(item, done);
    // Codex did not make it: never "Edited".
    let titles = if state == "refused" { ("Editing", "Not made") } else { titles };
    step("edit", titles, &paths.join(", "), state).with("add", add).with("del", del).with("diff", diff)
}

/// A write Codex refused before it began (`patch rejected: …`, core
/// `apply_patch.rs`): its server tells no item of it, only the model's own
/// call and the answer it was given, so the step is made from the patch.
/// It reads as an edit not made, with why.
pub fn refused_patch(id: &str, patch: &str, why: &str, folder: &str) -> J {
    let mut changes: Vec<J> = Vec::new();
    for line in patch.lines() {
        let named = [("*** Add File: ", "add"), ("*** Delete File: ", "delete"), ("*** Update File: ", "update")].into_iter().find_map(|(head, kind)| line.strip_prefix(head).map(|path| (path.trim(), kind)));
        if let Some((path, kind)) = named {
            changes.push(J::obj().with("path", path).with("kind", J::obj().with("type", kind)).with("diff", ""));
            continue;
        }
        let Some(change) = changes.last_mut() else { continue };
        if line.starts_with("*** ") {
            continue;
        }
        let kind = change.get("kind").and_then(|k| k.str("type")).unwrap_or_default().to_owned();
        let line = if kind == "add" { line.strip_prefix('+').unwrap_or(line) } else { line };
        let body = format!("{}{line}\n", change.str("diff").unwrap_or_default());
        change.set("diff", body);
    }
    let item = J::obj().with("type", "fileChange").with("id", id).with("status", "declined").with("changes", J::Arr(changes));
    let mut step = changed(&item, true, folder);
    let why = why.trim();
    let reason = why.strip_prefix("patch rejected:").map_or(why, str::trim);
    let title = if reason.contains("read-only sandbox") {
        "Not made, Codex may not write here"
    } else if reason.contains("outside of the project") {
        "Not made, it is outside the project"
    } else {
        "Not made"
    };
    step.set("title", title);
    step.set("out", why);
    step
}

/// A step Codex's own reviewer judged (`item/autoApprovalReview/completed`,
/// told before the step's end): one it refused says so, one whose review
/// failed or ran out of time says that, each with the reviewer's words.
/// Codex refuses what a review that failed was asked, and calls it denied
/// (guardian-reviewer `completion.rs`).
pub fn reviewed(step: &mut J, review: &J) {
    if step.str("kind") != Some("step") {
        return;
    }
    let why = review.str("rationale").map(str::trim).unwrap_or_default();
    let failed = why.starts_with("Automatic approval review failed");
    let (title, state) = match review.str("status") {
        Some("denied") if !failed => ("Refused by Codex’s reviewer", "refused"),
        Some("denied" | "timedOut") => ("Not run, Codex’s review failed", "failed"),
        Some("aborted") => ("Not run, its review was stopped", "stopped"),
        _ => return,
    };
    let title = if step.str("verb") == Some("edit") { title.replace("Not run", "Not made") } else { title.to_owned() };
    step.set("title", title);
    step.set("state", state);
    if !why.is_empty() && step.str("out").is_none_or(str::is_empty) {
        step.set("out", why);
    }
}

/// The words a tool gave.
fn said(parts: &[J]) -> String {
    let words = parts.iter().filter(|p| matches!(p.str("type"), Some("text" | "inputText" | "input_text"))).filter_map(|p| p.str("text"));
    words.collect::<Vec<_>>().join("\n")
}

fn called(item: &J, done: bool) -> J {
    let tool = item.str("tool").or_else(|| item.str("name")).unwrap_or_default();
    let what = match item.str("server").or_else(|| item.str("namespace")).filter(|s| !s.is_empty()) {
        Some(server) => format!("{server} · {tool}"),
        None => tool.to_owned(),
    };
    let failed = item.get("success") == Some(&J::Bool(false)) || item.get("error").is_some_and(|e| *e != J::Null);
    let mut step = step("tool", ("Calling", "Called"), &what, if done && failed { "failed" } else { state(item, done) });
    let parts = item.get("result").and_then(|r| r.get("content")).or_else(|| item.get("contentItems"));
    let words = item.get("error").and_then(|e| e.str("message")).map(str::to_owned).unwrap_or_else(|| said(parts.map(J::as_arr).unwrap_or_default()));
    if !words.is_empty() {
        step.set("out", words);
    }
    if let Some(ms) = item.num("durationMs") {
        step.set("ms", ms);
    }
    pictures::give(&mut step, parts, None);
    if let Some(given) = item.get("arguments") {
        // Some of its tools are given JSON as a text.
        let read = given.as_str().and_then(J::parse_agent);
        crate::chat::given::takes(&mut step, read.as_ref().unwrap_or(given));
    }
    step
}

fn sought(item: &J, done: bool) -> J {
    let action = item.get("action").cloned().unwrap_or_default();
    let query = || {
        let all: Vec<&str> = action.arr("queries").iter().filter_map(J::as_str).collect();
        if all.is_empty() { action.str("query").or_else(|| item.str("query")).unwrap_or_default().to_owned() } else { all.join(", ") }
    };
    let state = if done { "done" } else { "doing" };
    let url = action.str("url").unwrap_or_default();
    match action.str("type") {
        Some("openPage" | "open_page") if !url.is_empty() => step("fetch", ("Opening", "Opened"), url, state),
        Some("findInPage" | "find_in_page") if !url.is_empty() => step("fetch", ("Searching", "Searched"), &format!("{} in {url}", action.str("pattern").unwrap_or_default()), state),
        _ => step("fetch", ("Searching the web", "Searched the web"), &query(), state),
    }
}

fn asked(item: &J, done: bool) -> Option<J> {
    let titles = match item.str("tool")? {
        "spawnAgent" => ("Asking a sub-agent", "Asked a sub-agent"),
        "sendInput" | "sendMessage" | "followupTask" => ("Telling a sub-agent", "Told a sub-agent"),
        "wait" => ("Waiting for sub-agents", "Waited for sub-agents"),
        _ => return None,
    };
    // Who waits for them is not one of them.
    let verb = if item.str("tool") == Some("wait") { "tool" } else { "agent" };
    let mut step = step(verb, titles, line(item.str("prompt").unwrap_or_default()), state(item, done));
    let words: Vec<&str> = item.get("agentsStates").map(J::members).unwrap_or_default().iter().filter_map(|(_, agent)| agent.str("message")).filter(|m| !m.trim().is_empty()).collect();
    if done && !words.is_empty() {
        step.set("out", words.join("\n\n"));
    }
    learns(&mut step, helper(item));
    Some(step)
}

/// What Codex says of a sub-agent: its model, how hard that thinks, and what
/// it was given.
fn helper(item: &J) -> J {
    let said = |key: &str| item.str(key).map(str::trim).filter(|said| !said.is_empty());
    let known = [("model", "model"), ("effort", "reasoningEffort"), ("task", "prompt")];
    known.into_iter().filter_map(|(key, of)| Some((key, said(of)?))).fold(J::obj(), |agent, (key, said)| agent.with(key, said))
}

/// What a sub-agent did, told of it by its name.
fn met(item: &J) -> Option<J> {
    let title = match item.str("kind")? {
        "started" => "Asked a sub-agent",
        "interacted" => "Told a sub-agent",
        "interrupted" => "Stopped a sub-agent",
        _ => "Heard from a sub-agent",
    };
    let name = item.str("agentPath").unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let mut step = step("agent", (title, title), name, "done");
    learns(&mut step, helper(item));
    Some(step)
}

/// How an item is called in the chat: as Codex calls it, while that fits.
pub fn id(id: &str) -> String {
    if id.len() <= 64 && !id.contains(['"', '\\']) {
        return id.to_owned();
    }
    crate::sys::sha256(id.as_bytes())[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// The chat's item for one of Codex's that is `done` or goes on; none for
/// what a chat does not show. What a person said is `user`'s.
pub fn item(item: &J, done: bool, folder: &str) -> Option<J> {
    let words = |key: &str| item.str(key).unwrap_or_default().to_owned();
    let mut out = match item.str("type")? {
        "agentMessage" => J::obj().with("kind", "text").with("text", words("text")),
        "plan" => J::obj().with("kind", "text").with("text", words("text")).with("plan", true),
        "reasoning" => {
            let of = |key: &str| item.arr(key).iter().filter_map(J::as_str).filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join("\n\n");
            let text = Some(of("summary")).filter(|t| !t.is_empty()).unwrap_or_else(|| of("content"));
            if text.is_empty() {
                return None;
            }
            J::obj().with("kind", "thought").with("text", text)
        }
        "commandExecution" => ran(item, done, folder),
        "fileChange" => changed(item, done, folder),
        "mcpToolCall" | "dynamicToolCall" => called(item, done),
        // Of what a tool gave by another road only its pictures are told.
        "functionCallOutput" => {
            let mut step = called(item, done);
            pictures::give(&mut step, item.get("output"), None);
            step.get("pictures")?;
            step
        }
        "collabAgentToolCall" => asked(item, done)?,
        "subAgentActivity" => met(item)?,
        "webSearch" => sought(item, done),
        "imageView" => {
            let path = item.str("path").unwrap_or_default();
            let mut step = step("read", ("Looking at", "Looked at"), &shown_path(path, folder), if done { "done" } else { "doing" });
            // The picture as it was then: the file may have changed since.
            pictures::file(&mut step, Path::new(path), item.num("completedAtMs"));
            step
        }
        "imageGeneration" => {
            let mut step = step("tool", ("Making a picture", "Made a picture"), line(item.str("revisedPrompt").unwrap_or_default()), if item.get("failure").is_some_and(|f| *f != J::Null) { "failed" } else { state(item, done) });
            match (item.str("result"), item.str("savedPath")) {
                (Some(data), _) if !data.is_empty() => pictures::give(&mut step, Some(&J::Arr(vec![J::obj().with("type", "image").with("data", data)])), None),
                (_, Some(path)) => pictures::file(&mut step, Path::new(path), None),
                _ => {}
            }
            step
        }
        "sleep" => step("run", ("Waiting", "Waited"), &format!("{} s", (item.num("durationMs").unwrap_or(0.0) / 1000.0).round()), if done { "done" } else { "doing" }),
        "enteredReviewMode" => J::obj().with("kind", "note").with("tone", "plain").with("text", format!("Review: {}", line(item.str("review").unwrap_or_default()))),
        "exitedReviewMode" if done => J::obj().with("kind", "text").with("text", words("review")),
        "contextCompaction" if done => J::obj().with("kind", "note").with("tone", "plain").with("text", "The conversation was compacted.").with("of", "compact"),
        _ => return None,
    };
    if !done && matches!(out.str("kind"), Some("text" | "thought")) {
        out.set("open", true);
    }
    let J::Obj(mut members) = out else { return None };
    members.insert(0, ("id".to_owned(), J::Str(id(item.str("id")?))));
    Some(J::Obj(members))
}

/// What a person said to Codex, as an item of theirs that has no `id` yet.
pub fn user(item: &J) -> J {
    let content = item.arr("content");
    let mut text = content.iter().filter(|p| p.str("type") == Some("text")).filter_map(|p| p.str("text")).collect::<Vec<_>>().join("\n");
    let mut files = Vec::new();
    for part in content {
        let path = match part.str("type") {
            Some("localImage") => part.str("path").unwrap_or_default(),
            Some("image") => "",
            _ => continue,
        };
        // Its mark in the words stands for the picture.
        let mark = format!("[Image #{}]", files.len() + 1);
        text = text.replacen(&mark, "", 1);
        let name = path.rsplit('/').next().filter(|name| !name.is_empty()).unwrap_or("Picture");
        let mut file = J::obj().with("name", name).with("type", "image/png").with("bytes", 0u64);
        if let Some(facts) = Some(path).filter(|p| !p.is_empty()).and_then(|p| pictures::of_file(Path::new(p))) {
            file.set("type", facts.kind);
            file.set("bytes", std::fs::metadata(path).map_or(0, |m| m.len()));
            file.set("path", path);
            file.set("w", u64::from(facts.width));
            file.set("h", u64::from(facts.height));
        }
        files.push(file);
    }
    let mut user = J::obj().with("kind", "user").with("text", text.trim()).with("files", J::Arr(files)).with("state", "sent");
    if content.iter().any(|p| p.str("type") == Some("image")) {
        pictures::send(&mut user, item.get("content"), &[], None);
    }
    user
}

/// Whether what an MCP server seems to ask is Codex's own question, whether a
/// tool of it may run: it comes as a form without a field.
fn allows_a_tool(params: &J) -> bool {
    let asks = params.get("requestedSchema").and_then(|s| s.get("properties")).is_some_and(|p| !p.members().is_empty());
    params.str("mode") == Some("form") && !asks && params.get("_meta").and_then(|meta| meta.str("codex_approval_kind")) == Some("mcp_tool_call")
}

/// The answers Codex takes to a request, each as the chat's choice and as
/// what it is told: those it names, else those it always takes.
fn answers(method: &str, params: &J) -> Vec<(J, J)> {
    let choice = |id: &str, name: &str| J::obj().with("id", id).with("name", name);
    let plain = |decision: &str| J::obj().with("decision", decision);
    if method == "item/permissions/requestApproval" {
        let give = |scope: &str| J::obj().with("permissions", params.get("permissions").cloned().unwrap_or_default()).with("scope", scope);
        return vec![
            (choice("allow", "Allow").with("main", true), give("turn")),
            (choice("always", "Allow in this chat").with("standing", true), give("session")),
            (choice("deny", "Don’t Allow").with("no", true), J::obj().with("permissions", J::obj()).with("scope", "turn")),
        ];
    }
    if method == SERVER_ASKS {
        let meta = params.get("_meta").cloned().unwrap_or_default();
        let lasts = |how: &str| meta.get("persist").is_some_and(|p| p.as_str() == Some(how) || p.as_arr().iter().any(|p| p.as_str() == Some(how)));
        let accept = || J::obj().with("action", "accept").with("content", J::obj());
        let mut all = vec![(choice("allow", "Allow").with("main", true), accept())];
        for (how, id, name) in [("session", "always", "Allow in this chat"), ("always", "ever", "Always allow")] {
            if lasts(how) {
                all.push((choice(id, name).with("standing", true), accept().with("_meta", J::obj().with("persist", how))));
            }
        }
        all.push((choice("deny", "Don’t Allow").with("no", true), J::obj().with("action", "decline")));
        return all;
    }
    let command = bare(params.str("command").unwrap_or_default());
    let always = match method {
        "item/fileChange/requestApproval" => "Allow Edits for This Chat".to_owned(),
        _ if command.is_empty() || command.chars().count() > 40 => "Always allow this command in this chat".to_owned(),
        _ => format!("Always allow {command} in this chat"),
    };
    let named = params.arr("availableDecisions");
    let usual = ["accept", "acceptForSession", "decline"].map(J::from);
    let named = if named.is_empty() { &usual[..] } else { named };
    let declines = named.iter().any(|d| d.as_str() == Some("decline"));
    let of = |decision: &J| {
        if let Some(rule) = decision.get("acceptWithExecpolicyAmendment") {
            let words: Vec<&str> = rule.arr("execpolicy_amendment").iter().filter_map(J::as_str).collect();
            let rule = words.join(" ");
            let name = if rule.chars().count() <= 40 { format!("Always allow commands that begin with {rule}") } else { "Always allow commands that begin like this".to_owned() };
            return Some((choice("rule", &name).with("about", rule).with("standing", true), decision.clone()));
        }
        if let Some(rule) = decision.get("applyNetworkPolicyAmendment").and_then(|d| d.get("network_policy_amendment")) {
            let host = rule.str("host").unwrap_or_default();
            return Some(match rule.str("action") {
                Some("allow") => (choice("host", &format!("Always allow {host}")).with("standing", true), decision.clone()),
                _ => (choice("no-host", &format!("Never allow {host}")).with("no", true), decision.clone()),
            });
        }
        Some(match decision.as_str()? {
            "accept" => (choice("allow", "Allow").with("main", true), decision.clone()),
            "acceptForSession" if method == "item/fileChange/requestApproval" => (choice("always", &always).with("standing", true), decision.clone()),
            "acceptForSession" => (choice("always", &always).with("about", command.as_str()).with("standing", true), decision.clone()),
            "decline" => (choice("deny", "Don’t Allow").with("no", true), decision.clone()),
            // It ends the turn as well.
            "cancel" => (choice("cancel", if declines { "Don’t Allow and Stop" } else { "Don’t Allow" }).with("no", true), decision.clone()),
            _ => return None,
        })
    };
    let mut all: Vec<(J, J)> = named.iter().filter_map(of).map(|(choice, decision)| (choice, J::obj().with("decision", decision))).collect();
    if !all.iter().any(|(choice, _)| choice.flag("no")) {
        all.push((choice("deny", "Don’t Allow").with("no", true), plain("decline")));
    }
    all
}

/// What a yes lets Codex do beyond what it may already, a sentence each.
fn access(permissions: &J) -> Vec<String> {
    const ALL: &str = "all files";
    let mut all = Vec::new();
    if permissions.get("network").is_some_and(|n| n.flag("enabled")) {
        all.push("It may then use the network.".to_owned());
    }
    let files = permissions.get("fileSystem").cloned().unwrap_or_default();
    let mut may = |access: &str, place: &str| {
        all.push(match access {
            "write" if place == ALL => "It may then write anywhere.".to_owned(),
            "write" => format!("It may then write in {place}."),
            "deny" => format!("It still may not read {place}."),
            _ => format!("It may then read {place}."),
        })
    };
    for entry in files.arr("entries") {
        let path = entry.get("path").cloned().unwrap_or_default();
        let special = path.get("value").cloned().unwrap_or_default();
        let place = match special.str("kind") {
            Some("root") => ALL,
            Some("minimal") => "the system’s own files",
            Some("project_roots") => special.str("subpath").unwrap_or("the project’s folder"),
            Some("tmpdir" | "slash_tmp") => "temporary files",
            _ => path.str("path").or_else(|| path.str("pattern")).or_else(|| special.str("path")).unwrap_or("a place it does not name"),
        };
        may(entry.str("access").unwrap_or_default(), place);
    }
    // As an older Codex tells the same.
    if files.arr("entries").is_empty() {
        for access in ["read", "write"] {
            files.arr(access).iter().filter_map(J::as_str).for_each(|place| may(access, place));
        }
    }
    all
}

/// The card for what Codex asks with `method`, called `key`; `change` is the
/// chat's item of the edit it asks to make. None for what only its own
/// program can answer.
pub fn card(key: &str, method: &str, params: &J, change: Option<&J>) -> Option<J> {
    let mut card = J::obj().with("id", key).with("kind", "ask").with("state", "open").with("of", "allow");
    if let Some(step) = params.str("itemId") {
        card.set("step", id(step));
    }
    let mut why: Vec<String> = params.str("reason").filter(|r| !r.trim().is_empty()).map(str::to_owned).into_iter().collect();
    match method {
        "item/commandExecution/requestApproval" => {
            let command = bare(params.str("command").unwrap_or_default());
            let host = params.get("networkApprovalContext").and_then(|n| n.str("host"));
            card.set("title", if let Some(host) = host { format!("Allow access to {host}?") } else { "Run this command?".to_owned() });
            if command.is_empty() && host.is_none() {
                card.set("partial", PARTIAL);
            } else if !command.is_empty() {
                card.set("code", command);
            }
            why.extend(params.get("additionalPermissions").map(access).unwrap_or_default());
        }
        "item/fileChange/requestApproval" => {
            card.set("title", "Make these edits?");
            if let Some(what) = change.and_then(|c| c.str("what")) {
                card.set("what", what);
            }
            match change.and_then(|c| c.str("diff")).filter(|d| !d.is_empty()) {
                Some(diff) => {
                    card.set("code", diff);
                    card.set("diff", diff);
                }
                // Codex names the change by its item only.
                None => card.set("partial", PARTIAL),
            }
            why.extend(params.str("grantRoot").map(|root| format!("It may then write in {root}.")));
        }
        "item/permissions/requestApproval" => {
            card.set("title", "Allow more access?");
            let more = params.get("permissions").map(access).unwrap_or_default();
            if more.is_empty() {
                card.set("partial", PARTIAL);
            }
            why.extend(more);
        }
        // A tool of an MCP server; else a form or a page of one.
        SERVER_ASKS => {
            let meta = params.get("_meta").cloned().unwrap_or_default();
            if !allows_a_tool(params) {
                return form::card(J::obj().with("id", key), params);
            }
            card.set("title", params.str("message").unwrap_or("Use this tool?"));
            if let Some(given) = meta.get("tool_params").filter(|p| !p.members().is_empty()) {
                card.set("code", given.pretty());
            }
            why.extend(meta.str("tool_description").map(|d| line(d).to_owned()));
        }
        "item/tool/requestUserInput" => {
            let asked = params.arr("questions");
            // What is secret is typed there, where it does not show.
            if asked.is_empty() || asked.iter().any(|q| q.flag("isSecret")) {
                return None;
            }
            let questions: Vec<J> = asked
                .iter()
                .map(|q| {
                    let choices: Vec<J> = q.arr("options").iter().map(|o| J::obj().with("id", o.str("label").unwrap_or_default()).with("name", o.str("label").unwrap_or_default()).with("about", o.str("description").unwrap_or_default())).collect();
                    let own = q.flag("isOther") || choices.is_empty();
                    J::obj().with("id", q.str("id").unwrap_or_default()).with("title", q.str("question").or_else(|| q.str("header")).unwrap_or_default()).with("own", own).with("choices", J::Arr(choices))
                })
                .collect();
            card.set("of", "choose");
            card.set("title", questions[0].str("title").unwrap_or("A question"));
            card.set("questions", J::Arr(questions));
            card.set("notes", true);
            return Some(card);
        }
        _ => return None,
    }
    if !why.is_empty() {
        card.set("why", why.join("\n"));
    }
    Some(card.with("choices", J::Arr(answers(method, params).into_iter().map(|(choice, _)| choice).collect())))
}

/// What Codex is told for a person's answer to `card`'s request.
pub fn reply(method: &str, params: &J, answer: &J) -> J {
    if method == "item/tool/requestUserInput" {
        // Words of one's own go as Codex's own program gives them, and so do
        // the notes and files beside what was chosen.
        let own = |words: &str| J::Str(format!("user_note: {words}"));
        let mut all = J::obj();
        for asked in params.arr("questions") {
            let question = asked.str("id").unwrap_or_default();
            let given = answer.get("answers").and_then(|all| all.get(question));
            let offered = |value: &str| asked.arr("options").iter().any(|o| o.str("label") == Some(value));
            let chosen = given.map(J::as_arr).unwrap_or_default().iter().filter_map(J::as_str).map(|value| if offered(value) { J::from(value) } else { own(value) });
            let noted = beside::told(answer, question);
            let told: Vec<J> = chosen.chain(noted.as_deref().map(own)).collect();
            if given.is_some() || !told.is_empty() {
                all.set(question, J::obj().with("answers", J::Arr(told)));
            }
        }
        return J::obj().with("answers", all);
    }
    if method == SERVER_ASKS && !allows_a_tool(params) {
        return form::reply(answer);
    }
    let all = answers(method, params);
    let chosen = all.iter().find(|(choice, _)| choice.str("id") == answer.str("choice"));
    // An answer nobody offered is a no.
    let no = all.iter().find(|(choice, _)| choice.flag("no"));
    chosen.or(no).map(|(_, told)| told.clone()).unwrap_or_default()
}

/// A message's words and files as Codex takes them: a picture given whole
/// (`drive::whole`) by its `data`, or by where it is for Codex to read it;
/// every other file by its path.
pub fn input(text: &str, files: &[J], data: bool) -> J {
    let (mut input, mut text) = (Vec::new(), text.to_owned());
    for file in files {
        let path = file.str("path").unwrap_or_default();
        match (super::super::whole(file), data) {
            (true, false) => input.push(J::obj().with("type", "localImage").with("path", path)),
            (true, true) if let Some((kind, bytes)) = super::super::picture(file) => {
                input.push(J::obj().with("type", "image").with("url", format!("data:{kind};base64,{}", crate::resume::encoded(&bytes))));
            }
            _ => text += &super::super::path_words(file),
        }
    }
    let text = text.trim_start();
    if !text.is_empty() {
        input.push(J::obj().with("type", "text").with("text", text).with("text_elements", J::Arr(Vec::new())));
    }
    J::Arr(input)
}

/// What a person may choose: the models Codex offers and the one it uses,
/// and how much that thinks.
pub fn options(models: &[J], model: &str, effort: &str) -> Vec<J> {
    let option = |id: &str, name: &str, value: &str, shown: &str, choices: Vec<J>| J::obj().with("id", id).with("name", name).with("value", value).with("shown", shown).with("choices", J::Arr(choices));
    let named = |m: &J| {
        let mut choice = J::obj().with("id", m.str("id").unwrap_or_default()).with("name", m.str("displayName").unwrap_or_default());
        if let Some(about) = m.str("description").filter(|about| !about.is_empty()) {
            choice.set("about", about);
        }
        // How hard it can think, for whoever chooses it for a message that
        // still waits (0.52).
        let levels: Vec<J> = m.arr("supportedReasoningEfforts").iter().filter_map(|e| e.str("reasoningEffort")).map(J::from).collect();
        if !levels.is_empty() {
            choice.set("efforts", J::Arr(levels));
        }
        choice
    };
    let found = models.iter().find(|m| m.str("id") == Some(model) || m.str("model") == Some(model));
    let shown = found.and_then(|m| m.str("displayName")).unwrap_or(model);
    let mut all = Vec::new();
    // Before the server is found nothing is known of it.
    if !(shown.is_empty() && models.is_empty()) {
        all.push(option("model", "Model", model, shown, models.iter().filter(|m| !m.flag("hidden")).map(named).collect()));
    }
    let efforts: Vec<J> = found.map(|m| m.arr("supportedReasoningEfforts")).unwrap_or_default().iter().filter_map(|e| e.str("reasoningEffort")).map(|e| J::obj().with("id", e).with("name", crate::models::effort_label_of("codex", e))).collect();
    if !efforts.is_empty() {
        // The model's own, which holds while none was chosen (0.54).
        let own = found.and_then(|m| m.str("defaultReasoningEffort")).filter(|own| !own.is_empty());
        let effort = if effort.is_empty() { own.unwrap_or_default() } else { effort };
        let mut told = option("effort", "Effort", effort, &crate::models::effort_label_of("codex", effort), efforts);
        if let Some(own) = own {
            told.set("own", own);
        }
        all.push(told);
    }
    all
}

/// What Codex calls answering at the usual speed.
pub const USUAL: &str = "default";

/// The tier in which `model` answers faster, where it has one: Codex called
/// it by its speed alone before it listed tiers.
pub fn fast_tier<'m>(models: &'m [J], model: &str) -> Option<&'m str> {
    let found = models.iter().find(|m| m.str("id") == Some(model) || m.str("model") == Some(model))?;
    let tiers: Vec<&str> = found.arr("serviceTiers").iter().filter_map(|tier| tier.str("id")).chain(found.arr("additionalSpeedTiers").iter().filter_map(J::as_str)).collect();
    ["fast", "priority"].into_iter().find_map(|fast| tiers.iter().copied().find(|tier| *tier == fast))
}

/// How full the conversation is, from what Codex tells of its tokens: the
/// last request's, not the total, fill the window.
pub fn context(params: &J) -> Option<J> {
    let usage = params.get("tokenUsage")?;
    let used = usage.get("last").and_then(|l| l.num("totalTokens").or_else(|| l.num("inputTokens"))).unwrap_or(0.0);
    Some(J::obj().with("used", used).with("of", usage.num("modelContextWindow")?))
}

/// The tokens the whole conversation used, as Codex counts them: read
/// fresh, read from its cache, and written, thinking included.
pub fn usage(params: &J) -> Option<J> {
    let total = params.get("tokenUsage")?.get("total")?;
    let n = |k: &str| total.num(k).filter(|v| v.is_finite() && *v >= 0.).unwrap_or(0.);
    let cached = n("cachedInputTokens");
    let fresh = (n("inputTokens") - cached).max(0.);
    let written = n("outputTokens");
    (fresh + cached + written > 0.).then(|| J::obj().with("input", fresh).with("cached", cached).with("output", written))
}

/// How a turn ended.
pub fn ended(turn: &J) -> &'static str {
    match turn.str("status") {
        Some("completed") => "done",
        Some("interrupted") => "stopped",
        _ => "failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(line: &str, done: bool) -> String {
        item(&J::parse(line).unwrap(), done, "/w").map(|item| item.text()).unwrap_or_default()
    }

    #[test]
    fn a_step_codexs_reviewer_refused_or_failed_to_review_says_so_and_never_ran() {
        let refused = || item(&J::parse(r#"{"type":"commandExecution","id":"c","command":"echo x > /tmp/out","commandActions":[],"status":"declined"}"#).unwrap(), true, "/w").unwrap();
        let review = |line: &str| {
            let mut step = refused();
            reviewed(&mut step, &J::parse(line).unwrap());
            step.text()
        };
        let denied = review(r#"{"status":"denied","riskLevel":"high","rationale":"It writes outside the workspace."}"#);
        assert!(denied.contains(r#""title":"Refused by Codex’s reviewer""#) && denied.contains(r#""state":"refused""#) && denied.contains(r#""out":"It writes outside the workspace.""#), "{denied}");
        let failed = review(r#"{"status":"denied","riskLevel":null,"rationale":"Automatic approval review failed: the model did not answer."}"#);
        assert!(failed.contains(r#""title":"Not run, Codex’s review failed""#) && failed.contains(r#""state":"failed""#) && failed.contains("did not answer"), "{failed}");
        let late = review(r#"{"status":"timedOut","rationale":"Automatic approval review timed out."}"#);
        assert!(late.contains(r#""title":"Not run, Codex’s review failed""#), "{late}");
        // Allowed, it is what Codex then says of it.
        assert!(review(r#"{"status":"approved"}"#).contains(r#""title":"Not run""#));
    }

    #[test]
    fn a_command_is_told_as_a_person_writes_it_and_one_that_looks_by_what_it_looks_at() {
        let ran = |rest: &str, done| told(&format!(r#"{{"type":"commandExecution","id":"c",{rest}}}"#), done);
        assert_eq!(
            ran(r#""command":"/bin/zsh -lc 'cargo test'","commandActions":[{"type":"unknown","command":"cargo test"}],"status":"completed","aggregatedOutput":"ok\n","exitCode":0,"durationMs":12"#, true),
            r#"{"id":"c","kind":"step","verb":"run","title":"Ran","what":"cargo test","state":"done","out":"ok\n","exit":0,"ms":12}"#
        );
        let reads = r#""command":"sed -n 1,9p a.rs; cat b.rs","commandActions":[{"type":"read","command":"sed","name":"a.rs","path":"/w/src/a.rs"},{"type":"read","command":"cat","name":"b.rs","path":"/w/src/a.rs"}]"#;
        assert!(ran(&format!(r#"{reads},"status":"inProgress""#), false).contains(r#""verb":"read","title":"Reading","what":"src/a.rs","state":"doing""#));
        let search = r#""command":"rg -n todo src","commandActions":[{"type":"search","command":"rg","query":"todo","path":"src"}]"#;
        // Nothing found is no failure; nor is one that did not run a search.
        assert!(ran(&format!(r#"{search},"status":"failed","aggregatedOutput":"","exitCode":1"#), true).contains(r#""title":"Searched","what":"todo in src","state":"done""#));
        assert!(ran(&format!(r#"{search},"status":"failed","aggregatedOutput":"rg: no such","exitCode":2"#), true).contains(r#""state":"failed""#));
        assert!(ran(r#""command":"ls","commandActions":[{"type":"listFiles","command":"ls"}],"status":"completed""#, true).contains(r#""title":"Listed","what":"ls""#));
        // One a person ran is their command, whatever it does.
        assert!(ran(&format!(r#"{search},"source":"userShell","status":"completed""#), true).contains(r#""title":"You ran","what":"rg -n todo src""#));
        assert!(ran(r#""command":"rm x","commandActions":[],"status":"declined""#, true).contains(r#""state":"refused""#));
        assert!(ran(r#""command":"rm x","commandActions":[],"status":"declined""#, true).contains(r#""title":"Not run""#));
        // Where it ran is for the chat's own program.
        assert!(ran(r#""command":"cargo test","cwd":"/w/web","commandActions":[],"status":"completed""#, true).contains(r#""here":"/w/web""#));
    }

    #[test]
    fn changes_to_files_are_one_diff_with_the_lines_that_name_them() {
        let changed = |changes: &str| told(&format!(r#"{{"type":"fileChange","id":"f","status":"completed","changes":[{changes}]}}"#), true);
        assert!(changed(r#"{"path":"/w/a.rs","kind":{"type":"update","move_path":null},"diff":"@@ -1 +1 @@\n-a\n+b"}"#).contains(r#""title":"Edited","what":"a.rs","state":"done","add":1,"del":1,"diff":"--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-a\n+b\n""#));
        assert!(changed(r#"{"path":"/w/q.sql","kind":{"type":"update","move_path":null},"diff":"@@ -1,2 +1,2 @@\n--- DROP TABLE x;\n+++i;\n b"}"#).contains(r#""add":1,"del":1"#));
        assert!(changed(r#"{"path":"/w/n.txt","kind":{"type":"add"},"diff":"one\ntwo\n"}"#).contains(r#""title":"Wrote","what":"n.txt","state":"done","add":2,"del":0,"diff":"--- /dev/null\n+++ b/n.txt\n@@ -0,0 +1,2 @@\n+one\n+two\n""#));
        assert!(changed(r#"{"path":"/w/n.txt","kind":{"type":"delete"},"diff":"one\n"}"#).contains(r#""title":"Deleted","what":"n.txt","state":"done","add":0,"del":1,"diff":"--- a/n.txt\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-one\n""#));
        let moved = changed(r#"{"path":"/w/a.rs","kind":{"type":"update","move_path":"/w/b.rs"},"diff":"@@ -1 +1 @@\n-a\n+b\n\nMoved to: /w/b.rs"},{"path":"/w/c.rs","kind":{"type":"add"},"diff":"c\n"}"#);
        assert!(moved.contains(r#""title":"Edited","what":"a.rs, c.rs""#) && moved.contains(r#"--- a/a.rs\n+++ b/b.rs\n@@ -1 +1 @@\n-a\n+b\n--- /dev/null"#), "{moved}");
    }

    #[test]
    fn tools_searches_and_sub_agents_are_steps_and_what_a_chat_does_not_show_is_none() {
        assert!(told(r#"{"type":"mcpToolCall","id":"m","server":"lab","tool":"paint","status":"completed","result":{"content":[{"type":"text","text":"Painted"}]},"durationMs":3}"#, true).contains(r#""verb":"tool","title":"Called","what":"lab · paint","state":"done","out":"Painted","ms":3"#));
        assert!(told(r#"{"type":"mcpToolCall","id":"m","server":"lab","tool":"paint","status":"completed","error":{"message":"No paint"}}"#, true).contains(r#""state":"failed","out":"No paint""#));
        assert!(told(r#"{"type":"webSearch","id":"w","query":"rust kqueue","action":{"type":"search","query":"rust kqueue","queries":null}}"#, true).contains(r#""title":"Searched the web","what":"rust kqueue""#));
        assert!(told(r#"{"type":"webSearch","id":"w","query":"","action":{"type":"openPage","url":"https://e.com"}}"#, true).contains(r#""title":"Opened","what":"https://e.com""#));
        assert!(told(r#"{"type":"collabAgentToolCall","id":"a","tool":"spawnAgent","status":"completed","prompt":"Look\nthere","agentsStates":{}}"#, true).contains(r#""verb":"agent","title":"Asked a sub-agent","what":"Look","state":"done""#));
        // What it was given, whole, and who does it, where Codex says that.
        assert!(told(r#"{"type":"collabAgentToolCall","id":"a","tool":"spawnAgent","status":"completed","prompt":"Look\nthere","model":"gpt-9","reasoningEffort":"low","agentsStates":{}}"#, true).contains(r#""agent":{"model":"gpt-9","effort":"low","task":"Look\nthere"}"#));
        assert!(!told(r#"{"type":"collabAgentToolCall","id":"a","tool":"wait","status":"completed","prompt":null,"model":"gpt-9","agentsStates":{}}"#, true).contains(r#""agent":"#));
        assert_eq!(told(r#"{"type":"reasoning","id":"r","summary":[],"content":[]}"#, true), "");
        assert_eq!(told(r#"{"type":"reasoning","id":"r","summary":["**One**","Two"],"content":["raw"]}"#, true), r#"{"id":"r","kind":"thought","text":"**One**\n\nTwo"}"#);
        assert_eq!(told(r#"{"type":"hookPrompt","id":"h"}"#, true), "");
        // A name too long for a client is a short one of its own.
        assert_eq!((id("call_1").as_str(), id(&"x".repeat(90)).len()), ("call_1", 32));
    }

    fn asked(method: &str, params: &str) -> (J, J) {
        let params = J::parse(params).unwrap();
        (card("k", method, &params, None).unwrap_or(J::Null), params)
    }

    fn names(card: &J) -> Vec<String> {
        card.arr("choices").iter().filter_map(|c| c.str("name")).map(str::to_owned).collect()
    }

    fn answered(method: &str, params: &J, choice: &str) -> String {
        reply(method, params, &J::obj().with("choice", choice)).text()
    }

    #[test]
    fn what_codex_asks_is_a_card_whose_choices_are_the_answers_it_takes() {
        let command = "item/commandExecution/requestApproval";
        let (shown, params) = asked(command, r#"{"itemId":"c","command":"curl https://e.com","networkApprovalContext":{"host":"e.com","protocol":"https"},"availableDecisions":["accept","acceptForSession",{"applyNetworkPolicyAmendment":{"network_policy_amendment":{"host":"e.com","action":"allow"}}},{"applyNetworkPolicyAmendment":{"network_policy_amendment":{"host":"e.com","action":"deny"}}},"cancel"]}"#);
        assert_eq!(shown.str("title"), Some("Allow access to e.com?"));
        assert_eq!(names(&shown), ["Allow", "Always allow curl https://e.com in this chat", "Always allow e.com", "Never allow e.com", "Don’t Allow"]);
        assert_eq!(answered(command, &params, "host"), r#"{"decision":{"applyNetworkPolicyAmendment":{"network_policy_amendment":{"host":"e.com","action":"allow"}}}}"#);
        assert_eq!(answered(command, &params, "cancel"), r#"{"decision":"cancel"}"#);
        // One nobody offered is a no.
        assert_eq!(answered(command, &params, "everything"), r#"{"decision":{"applyNetworkPolicyAmendment":{"network_policy_amendment":{"host":"e.com","action":"deny"}}}}"#);
        // An older Codex names no answers.
        let (shown, params) = asked(command, r#"{"itemId":"c","command":"make","additionalPermissions":{"network":{"enabled":true},"fileSystem":{"read":null,"write":["/opt"]}}}"#);
        assert_eq!(names(&shown), ["Allow", "Always allow make in this chat", "Don’t Allow"]);
        assert_eq!(shown.str("why"), Some("It may then use the network.\nIt may then write in /opt."));
        assert_eq!(answered(command, &params, "deny"), r#"{"decision":"decline"}"#);

        let more = "item/permissions/requestApproval";
        let (shown, params) = asked(more, r#"{"itemId":"c","reason":"To install","permissions":{"network":{"enabled":true},"fileSystem":null}}"#);
        assert_eq!((shown.str("title"), shown.str("why")), (Some("Allow more access?"), Some("To install\nIt may then use the network.")));
        assert_eq!(answered(more, &params, "always"), r#"{"permissions":{"network":{"enabled":true},"fileSystem":null},"scope":"session"}"#);
        assert_eq!(answered(more, &params, "deny"), r#"{"permissions":{},"scope":"turn"}"#);
        let (shown, _) = asked(more, r#"{"itemId":"c","permissions":{"network":null,"fileSystem":{"read":["/etc"],"write":null,"entries":[{"access":"read","path":{"type":"special","value":{"kind":"root"}}},{"access":"write","path":{"type":"path","path":"/opt"}},{"access":"write","path":{"type":"special","value":{"kind":"root"}}},{"access":"deny","path":{"type":"glob_pattern","pattern":"**/.env"}}]}}}"#);
        assert_eq!(shown.str("why"), Some("It may then read all files.\nIt may then write in /opt.\nIt may then write anywhere.\nIt still may not read **/.env."));
        // One that asks for what this does not know is no card to allow.
        assert!(asked(more, r#"{"itemId":"c","permissions":{"camera":true}}"#).0.str("partial").is_some());

        let tool = SERVER_ASKS;
        let (shown, params) = asked(tool, r#"{"mode":"form","message":"Allow lab to run paint?","requestedSchema":{"type":"object","properties":{}},"_meta":{"codex_approval_kind":"mcp_tool_call","tool_params":{"colour":"blue"},"tool_description":"Paints\nthe wall","persist":["session"]}}"#);
        assert_eq!((shown.str("title"), shown.str("why"), names(&shown)), (Some("Allow lab to run paint?"), Some("Paints"), vec!["Allow".to_owned(), "Allow in this chat".into(), "Don’t Allow".into()]));
        assert_eq!(answered(tool, &params, "always"), r#"{"action":"accept","content":{},"_meta":{"persist":"session"}}"#);
        assert_eq!(answered(tool, &params, "deny"), r#"{"action":"decline"}"#);
        // What a server asks itself: a form, a yes or a no, a page.
        let (shown, params) = asked(tool, r#"{"serverName":"lab","mode":"openai/form","message":"Your name?","requestedSchema":{"type":"object","properties":{"name":{"type":"string"}}}}"#);
        assert_eq!((shown.str("id"), shown.str("of"), shown.str("server"), shown.arr("fields").len()), (Some("k"), Some("form"), Some("lab"), 1));
        assert_eq!(reply(tool, &params, &J::parse(r#"{"form":{"name":"Ada"}}"#).unwrap()).text(), r#"{"action":"accept","content":{"name":"Ada"}}"#);
        assert_eq!(answered(tool, &params, "decline"), r#"{"action":"decline"}"#);
        let (shown, params) = asked(tool, r#"{"serverName":"lab","mode":"form","message":"Go on?","requestedSchema":{"type":"object","properties":{}}}"#);
        assert_eq!((names(&shown), answered(tool, &params, "accept")), (vec!["Accept".to_owned(), "Decline".into()], r#"{"action":"accept","content":{}}"#.to_owned()));
        let (shown, params) = asked(tool, r#"{"serverName":"lab","mode":"url","message":"Sign in","url":"https://e.com","elicitationId":"u1"}"#);
        assert_eq!((shown.str("url"), answered(tool, &params, "done")), (Some("https://e.com"), r#"{"action":"accept"}"#.to_owned()));
        // A question: a choice, words of one's own, and what goes beside them.
        let input = "item/tool/requestUserInput";
        let (shown, params) = asked(input, r#"{"questions":[{"id":"q","question":"Which?","isOther":true,"options":[{"label":"Red"}]},{"id":"r","question":"And?","options":[{"label":"Now"}]}]}"#);
        assert!(shown.flag("notes"));
        let given = r#"{"answers":{"q":["Red"],"r":["at noon"]},"notes":{"q":"a deep one"},"files":{"q":[{"path":"/up/a.png","type":"image/png"}]}}"#;
        assert_eq!(reply(input, &params, &J::parse(given).unwrap()).text(), r#"{"answers":{"q":{"answers":["Red","user_note: a deep one\n\nAttached image: \"/up/a.png\""]},"r":{"answers":["user_note: at noon"]}}}"#);
        assert_eq!(reply(input, &params, &J::parse(r#"{"answers":{},"notes":{"r":"later"}}"#).unwrap()).text(), r#"{"answers":{"r":{"answers":["user_note: later"]}}}"#);
        // One that a chat cannot show, a secret and what nobody knows yet are
        // its program's.
        for (method, params) in [
            (tool, r#"{"mode":"form","message":"Your name?","requestedSchema":{"type":"object","properties":{"name":{"type":"object"}}}}"#),
            (tool, r#"{"mode":"url","message":"Sign in","url":"file:///etc/passwd"}"#),
            ("item/tool/requestUserInput", r#"{"questions":[{"id":"q","question":"Token?","isSecret":true,"options":[]}]}"#),
            ("item/something/new", "{}"),
        ] {
            assert_eq!(asked(method, params).0, J::Null, "{method} {params}");
        }
    }

    #[test]
    fn a_person_s_words_come_with_their_pictures_and_go_by_where_those_are() {
        let said = user(&J::parse(r#"{"type":"userMessage","content":[{"type":"localImage","path":"/nowhere/shot.png"},{"type":"text","text":"[Image #1] What is it?"}]}"#).unwrap());
        assert_eq!((said.str("text"), said.arr("files")[0].str("name")), (Some("What is it?"), Some("shot.png")));
        // A picture of at most 5 MB goes for Codex to read, a larger one and
        // any other file by its path in the words.
        let dir = std::env::temp_dir().join(format!("ms-codex-input-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str, kind: &str, size: u64| {
            let path = dir.join(name);
            std::fs::File::create(&path).unwrap().set_len(size).unwrap();
            J::obj().with("name", name).with("type", kind).with("path", path.display().to_string())
        };
        let files = [file("shot.png", "image/png", 812), file("log.txt", "text/plain", 3), file("orbit.png", "image/png", 12 << 20)];
        let at = dir.display().to_string();
        assert_eq!(
            input("Look", &files, false).text(),
            format!(r#"[{{"type":"localImage","path":"{at}/shot.png"}},{{"type":"text","text":"Look\n\n[Attached file: {at}/log.txt]\n\n[Attached file: {at}/orbit.png]\norbit.png, 12 MB, is given by its path.","text_elements":[]}}]"#)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
