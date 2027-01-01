//! Pi's own file of a conversation (its session): one JSON object a line, a
//! header and then entries, each message as it was said. Read whole for a
//! conversation taken up as a chat, from a point on for what was said in a
//! Terminal, and as it grows for one followed there. A line that cannot be
//! read is left; nothing in it is trusted to be there.
//!
//! The file is a tree: each row names the one it follows, and the last is
//! where the conversation ends. Gone back in, it grows another branch, and
//! only what is on the way to its end is said in it.

use crate::chat::failed::{self, Failed, Kind};
use crate::chat::js::J;
use crate::chat::pictures::{self, Book, Place};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Of a long conversation, how much of its end keeps the steps' outputs
/// and diffs.
const KEPT: u64 = 16 << 20;
/// The most read of the file at once.
const CHUNK: usize = 4 << 20;
/// How much a command of the person's keeps of its output as it runs: at its
/// end Pi tells that anew.
const RUNS: usize = 64 << 10;

/// A step that has not ended yet: its item, its tool and what it was given.
#[derive(Debug, Clone)]
struct Open {
    item: J,
    tool: String,
    args: J,
    began: f64,
}

/// What the file tells, as a chat's items.
#[derive(Debug, Default)]
pub struct Said {
    folder: String,
    /// The turn that runs: its id and when it began.
    turn: Option<(String, f64)>,
    /// How that turn ends, as its last answer said so far.
    end: Option<&'static str>,
    /// Pi said something in it.
    spoke: bool,
    steps: HashMap<String, Open>,
    items: Vec<J>,
    /// The model and effort it was told last, and its name.
    pub model: Option<String>,
    pub effort: Option<String>,
    pub title: Option<String>,
    /// Where the line being read is, for the pictures in it.
    pub here: Option<(Book, u64, usize)>,
    /// The line is far from the end: no outputs, no diffs.
    pub lean: bool,
    /// The last time a line told, and the last time the turn that runs did.
    pub last: f64,
    worked: f64,
    /// How often it was compacted.
    pub summaries: u32,
    /// What Moonship's extension did in it last, where nothing was said
    /// since.
    pub moved: Option<Moved>,
}

/// A row of Moonship's extension (`extensions/pi-v2.js`): Pi itself writes
/// down no going back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Moved {
    /// Back to before the message of this row.
    Back(String),
    /// And that undone.
    Undone,
}

impl Said {
    pub fn new(folder: &str) -> Said {
        Said { folder: folder.to_owned(), ..Said::default() }
    }

    /// The items read since the last time.
    pub fn take(&mut self) -> Vec<J> {
        std::mem::take(&mut self.items)
    }

    /// Whether a turn runs, as far as the file tells.
    pub fn running(&self) -> bool {
        self.turn.is_some()
    }

    /// The turn that runs.
    pub fn turn(&self) -> Option<String> {
        self.turn.as_ref().map(|(id, _)| id.clone())
    }

    /// Whether the last answer in it said how it ends.
    pub fn answered(&self) -> bool {
        self.end.is_some()
    }

    /// Ends the turn that runs, as its last answer said, else done: nothing
    /// more of it will come.
    pub fn finish(&mut self) {
        self.rests(0.0);
    }

    /// The same as Pi waits, whose program began at `began`: a turn from before
    /// that was cut off with the program that ran it, where its message had no
    /// answer yet or a step in it no end. After its steps Pi's extensions may
    /// end one by themselves, and the file does not tell that.
    pub fn rests(&mut self, began: f64) {
        let last = if self.worked > 0.0 { self.worked } else { self.last };
        let cut = last < began && (!self.spoke || !self.steps.is_empty());
        self.close(self.end.unwrap_or(if cut { "unknown" } else { "done" }), last);
    }

    /// Ends it as `how`, with what was open in it.
    pub fn close(&mut self, how: &'static str, when: f64) {
        let Some((id, began)) = self.turn.take() else { return };
        for (_, open) in std::mem::take(&mut self.steps) {
            let state = if how == "done" { "done" } else { "stopped" };
            self.items.push(open.item.with("state", state));
        }
        let ms = (when - began).max(0.0);
        self.items.push(J::obj().with("id", id.as_str()).with("kind", "turn").with("began", began).with("end", how).with("ms", ms));
        self.end = None;
    }

    fn begin(&mut self, id: String, when: f64) {
        self.items.push(J::obj().with("id", id.as_str()).with("kind", "turn").with("began", when));
        self.turn = Some((id, when));
        (self.end, self.spoke) = (None, false);
        self.worked = when;
    }

    fn in_turn(&self, item: J) -> J {
        match &self.turn {
            Some((turn, _)) => item.with("turn", turn.as_str()),
            None => item,
        }
    }

    fn place(&self, key: &str) -> Option<Place> {
        let (book, at, len) = self.here.clone()?;
        Some(Place { book, at, len, key: key.to_owned() })
    }

    /// One line of the file.
    #[cfg(test)]
    pub fn line(&mut self, line: &[u8]) {
        if let Some(entry) = row(line) {
            self.row(&entry);
        }
    }

    /// One row of the file.
    fn row(&mut self, entry: &J) {
        let id = entry.str("id").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).take(64).collect::<String>();
        let when = entry.str("timestamp").and_then(super::super::claude::iso_ms).unwrap_or(self.last);
        if when > self.last {
            self.last = when;
        }
        let before = self.items.len();
        self.said(entry, &id, when);
        for item in &mut self.items[before..] {
            item.set(crate::chat::talk::now::WROTE, when);
        }
    }

    fn said(&mut self, entry: &J, id: &str, when: f64) {
        match entry.str("type").unwrap_or_default() {
            "message" if !id.is_empty() => {
                self.moved = None;
                let message = entry.get("message").cloned().unwrap_or_default();
                self.message(id, &message, when);
            }
            "custom" if entry.str("customType") == Some("moonship") => {
                let data = entry.get("data").cloned().unwrap_or_default();
                match data.str("did") {
                    Some("back") => self.moved = data.str("to").map(|to| Moved::Back(to.to_owned())),
                    Some("undo") => self.moved = Some(Moved::Undone),
                    _ => {}
                }
            }
            "model_change" => {
                if let (Some(provider), Some(model)) = (entry.str("provider"), entry.str("modelId")) {
                    self.model = Some(format!("{provider}/{model}"));
                }
            }
            "thinking_level_change" => self.effort = entry.str("thinkingLevel").map(str::to_owned),
            "session_info" => self.title = entry.str("name").map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned),
            "compaction" if !id.is_empty() => {
                self.summaries += 1;
                // A compaction, as the live chat tells it; its size before,
                // all Pi's file keeps of its sizes.
                let mut note = J::obj().with("id", format!("c-{id}")).with("kind", "note").with("tone", "plain").with("text", "The conversation was compacted.").with("of", "compact");
                if let Some(before) = entry.num("tokensBefore").filter(|n| n.is_finite() && *n > 0.) {
                    note.set("before", before);
                }
                let note = self.in_turn(note);
                self.items.push(note);
            }
            "branch_summary" if !id.is_empty() => {
                let note = J::obj().with("id", format!("c-{id}")).with("kind", "note").with("tone", "plain").with("text", "It went back to an earlier point of the conversation.");
                let note = self.in_turn(note);
                self.items.push(note);
            }
            _ => {}
        }
    }

    fn message(&mut self, id: &str, message: &J, when: f64) {
        let role = message.str("role").unwrap_or_default();
        if self.turn.is_some() && role != "user" && when > self.worked {
            self.worked = when;
        }
        match role {
            "user" => {
                // A new message of the person's: the turn before is over.
                if self.turn.is_some() {
                    self.finish();
                }
                let content = message.get("content");
                let mut user = J::obj().with("id", format!("u-{id}")).with("kind", "user").with("text", words(content)).with("files", J::Arr(Vec::new())).with("state", "sent").with("by", "Terminal");
                pictures::send(&mut user, content, &[], self.place(id));
                self.items.push(user);
                self.begin(format!("t-{id}"), when);
            }
            "assistant" => {
                // One it began by itself.
                if self.turn.is_none() {
                    self.begin(format!("t-{id}"), when);
                }
                self.spoke = true;
                if let (Some(provider), Some(model)) = (message.str("provider"), message.str("model")) {
                    self.model = Some(format!("{provider}/{model}"));
                }
                for (k, part) in message.arr("content").iter().enumerate() {
                    match part.str("type").unwrap_or_default() {
                        "text" => {
                            let text = part.str("text").unwrap_or_default();
                            if !text.trim().is_empty() {
                                let item = J::obj().with("id", format!("r-{id}.{k}")).with("kind", "text").with("text", text);
                                let item = self.in_turn(item);
                                self.items.push(item);
                            }
                        }
                        "thinking" => {
                            let text = part.str("thinking").unwrap_or_default();
                            if !text.trim().is_empty() {
                                let kind = if narrates(part) { "text" } else { "thought" };
                                let item = J::obj().with("id", format!("r-{id}.{k}")).with("kind", kind).with("text", text);
                                let item = self.in_turn(item);
                                self.items.push(item);
                            }
                        }
                        "toolCall" => {
                            let Some(call) = part.str("id").filter(|c| !c.is_empty()).map(str::to_owned) else { continue };
                            let tool = part.str("name").unwrap_or_default().to_owned();
                            let args = part.get("arguments").cloned().unwrap_or_default();
                            let mut item = step(&call, &tool, &args, &self.folder);
                            if let Some(diff) = change(&tool, &args, &self.folder, None).filter(|_| !self.lean) {
                                counted(&mut item, &diff);
                            }
                            let item = self.in_turn(item);
                            self.items.push(item.clone());
                            self.steps.insert(call, Open { item, tool, args, began: when });
                        }
                        _ => {}
                    }
                }
                match message.str("stopReason").unwrap_or_default() {
                    "error" => {
                        let said = message.str("errorMessage").unwrap_or("The turn failed.");
                        let note = failed(said, message.str("provider")).on(J::obj().with("id", format!("r-{id}-error")));
                        let note = self.in_turn(note);
                        self.items.push(note);
                        self.end = Some("failed");
                    }
                    "aborted" => self.end = Some("stopped"),
                    "length" => {
                        let note = J::obj().with("id", format!("r-{id}-length")).with("kind", "note").with("tone", "warn").with("text", "It ran out of room for its answer.");
                        let note = self.in_turn(note);
                        self.items.push(note);
                        self.end = Some("done");
                    }
                    "toolUse" | "pending" | "deferred" => {}
                    _ => self.end = Some("done"),
                }
            }
            "toolResult" => {
                let call = message.str("toolCallId").unwrap_or_default();
                let Some(open) = self.steps.remove(call) else { return };
                let mut item = ended(open.item, &open.tool, message.get("content"), message.get("details"), message.flag("isError"), &self.folder);
                item.set("ms", (when - open.began).max(0.0));
                pictures::give(&mut item, message.get("content"), self.place(id));
                item.set(crate::chat::ran::ENDED, when);
                if self.lean {
                    if item.remove("out").is_some_and(|out| out != J::from("")) {
                        item.set(crate::chat::ran::PART, true);
                    }
                    item.remove("diff");
                }
                let _ = open.args;
                self.items.push(item);
            }
            // A command the person ran with `!` in Pi's prompt.
            "bashExecution" => {
                let command = message.str("command").unwrap_or_default();
                let exit = message.num("exitCode");
                let state = if message.flag("cancelled") {
                    "stopped"
                } else if exit.is_some_and(|code| code != 0.0) {
                    "failed"
                } else {
                    "done"
                };
                let title = if message.flag("excludeFromContext") { UNREAD.1 } else { "Ran" };
                let mut item = J::obj().with("id", format!("b-{id}")).with("kind", "step").with("verb", "run").with("title", title).with("what", command).with("state", state).with("by", "you").with("began", when);
                if let Some(short) = super::super::short(command, &self.folder) {
                    item.set("short", short);
                }
                if !self.lean {
                    output(&mut item, message.str("output").unwrap_or_default());
                }
                if let Some(exit) = exit {
                    item.set("exit", exit);
                }
                let item = self.in_turn(item);
                self.items.push(item);
            }
            // What an extension shows in the conversation.
            "custom" if message.flag("display") => {
                let text = words(message.get("content"));
                if !text.trim().is_empty() {
                    let note = J::obj().with("id", format!("x-{id}")).with("kind", "note").with("tone", "plain").with("text", text);
                    let note = self.in_turn(note);
                    self.items.push(note);
                }
            }
            _ => {}
        }
    }
}

/// What a command run with `!!` says while it runs and once it ran: Pi
/// reads none of its output.
pub const UNREAD: (&str, &str) = ("Running, kept from Pi", "Ran, kept from Pi");

/// Whether a part of an answer is thinking whose words are to the person, as
/// some of Claude's models send what they say between their steps.
pub fn narrates(part: &J) -> bool {
    part.str("type") == Some("thinking") && part.str("thinkingSignature").is_some_and(crate::chat::narrates)
}

/// The words of a message: its text, or its text parts one after another.
pub fn words(content: Option<&J>) -> String {
    match content {
        Some(J::Str(text)) => text.clone(),
        Some(J::Arr(parts)) => parts.iter().filter(|p| p.str("type") == Some("text")).filter_map(|p| p.str("text")).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// A failure as Pi tells it: what kind it is by the status its provider put
/// at the head of its answer, with the sentence in that.
pub fn failed(said: &str, provider: Option<&str>) -> Failed {
    if signed_out(said) {
        // Pi's own words name its /login and where its documents are: the
        // first paragraph says what happened.
        let first = said.split("\n\n").next().unwrap_or(said).trim();
        let to = provider.map_or("the provider of this model", name_of);
        return Failed::new(Kind::SignIn, format!("Pi is not signed in to {to}.")).saying(&sentence(first, None));
    }
    // Its provider's own code for one whose credit is used up, which comes
    // with the status of one that asks too often.
    let status = if said.contains(r#""insufficient_quota""#) { Some(402.0) } else { http_status(said).map(f64::from) };
    failed::by_status("Pi", provider.map(name_of), status, &sentence(said, None))
}

/// What a person reads of a failure: Pi passes on a provider's answer as
/// it came, as `429: {"message":"You exceeded your current quota…"}`; of
/// that, the sentence the provider wrote, after its name where Pi tells
/// it. Words with no answer in them stay as Pi said them.
pub fn sentence(said: &str, provider: Option<&str>) -> String {
    // An answer begins where a brace opens a name in quotes; a brace in
    // plain words begins none.
    let Some(at) = said.match_indices('{').map(|(at, _)| at).find(|at| said[at + 1..].trim_start().starts_with('"')) else { return said.to_owned() };
    let end = said.rfind('}').filter(|end| *end > at);
    let answer = end.and_then(|end| J::parse(&said[at..=end]));
    let words = match &answer {
        Some(answer) => message_in(answer).map(str::to_owned),
        // Cut short: its message, as far as it came.
        None => said[at..].split_once(r#""message":""#).map(|(_, rest)| {
            let end = rest.char_indices().find(|(i, c)| *c == '"' && !rest[..*i].ends_with('\\')).map_or(rest.len(), |(i, _)| i);
            rest[..end].replace("\\n", " ").replace("\\\"", "\"")
        }),
    };
    let Some(words) = words.map(|w| w.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|w| !w.is_empty()) else {
        // No sentence in an answer that ends it: what came before it, or
        // that it was refused. Words around anything else stay whole.
        let last = answer.is_some() && end.is_some_and(|end| said.get(end + 1..).is_some_and(|after| after.trim().is_empty()));
        if !last {
            return said.to_owned();
        }
        let before = said[..at].trim().trim_end_matches(':').trim();
        let before = if before.is_empty() || before.bytes().all(|b| b.is_ascii_digit()) { "It refused the request." } else { before };
        return provider.map_or_else(|| before.to_owned(), |provider| format!("{}: {before}", name_of(provider)));
    };
    provider.map_or_else(|| words.clone(), |provider| format!("{}: {words}", name_of(provider)))
}

/// The sentence of a provider's answer: its `message`, that of its
/// `error`, or its `error` itself.
fn message_in(answer: &J) -> Option<&str> {
    let message = answer.str("message").filter(|m| !m.trim().is_empty());
    message.or_else(|| answer.get("error").and_then(|e| e.as_str().filter(|m| !m.trim().is_empty()).or_else(|| message_in(e)))).or_else(|| answer.str("detail"))
}

/// A provider as people name it, by Pi's name of it.
fn name_of(provider: &str) -> &str {
    match provider {
        "anthropic" => "Anthropic",
        "openai" | "openai-codex" => "OpenAI",
        "google" | "google-gemini-cli" => "Google",
        "google-vertex" => "Google Vertex",
        "amazon-bedrock" => "Amazon Bedrock",
        "azure-openai-responses" => "Azure OpenAI",
        "github-copilot" => "GitHub Copilot",
        "openrouter" => "OpenRouter",
        "xai" => "xAI",
        "groq" => "Groq",
        "cerebras" => "Cerebras",
        "mistral" => "Mistral",
        "deepseek" => "DeepSeek",
        other => other,
    }
}

/// Whether Pi failed for want of a sign-in: ported from Orca's
/// `src/main/pi/rpc/prompts/rpc-prompt-delivery.ts` (`piRpcFailureFact`,
/// MIT), which tells a missing key, a refused sign-in and an OAuth refresh
/// that cannot be repaired from a failure that passes.
pub fn signed_out(error: &str) -> bool {
    if error.starts_with("No API key found for ") || (error.starts_with("Authentication failed for ") && error.contains("Run '/login ")) {
        return true;
    }
    if error.starts_with("OAuth refresh failed for ") {
        let lower = error.to_lowercase();
        let dead = ["invalid_grant", "invalid_token", "unauthorized_client"].iter().any(|w| lower.contains(w)) || words_of(&lower).any(|w| w == "revoked");
        let unauthorized = words_of(&lower).any(|w| w == "401") && !temporary(&lower);
        return dead || expired_refresh_token(&lower) || unauthorized;
    }
    http_status(error) == Some(401)
}

/// The words of a text, split where a regular expression's `\b` would.
fn words_of(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty())
}

/// "refresh token" (or refresh_token, refreshtoken) and then "expired" on
/// the same line.
fn expired_refresh_token(lower: &str) -> bool {
    lower.lines().any(|line| {
        let squeezed: String = line.chars().filter(|c| !c.is_whitespace() && *c != '_').collect();
        squeezed.find("refreshtoken").is_some_and(|at| squeezed[at..].contains("expired"))
    })
}

/// A failure that may pass by itself: the network, a limit, the server.
fn temporary(lower: &str) -> bool {
    const PASSING: [&str; 22] = [
        "timeout", "network", "fetch failed", "econnrefused", "econnreset", "etimedout", "enotfound", "enetunreach", "ehostunreach", "failedtoopensocket", "eai_again",
        "socket hang up", "ratelimit", "rate limit", "rate-limit", "rate_limit", "too many requests", "temporar", "unavailable", "forbidden", "permission_denied", "cloudflare",
    ];
    PASSING.iter().any(|w| lower.contains(w))
        || lower.contains("captcha")
        || words_of(lower).any(|w| matches!(w, "408" | "425" | "429") || (w.len() == 3 && w.starts_with('5') && w.bytes().all(|b| b.is_ascii_digit())))
}

/// The HTTP status a provider put at the head of its error: "401 …",
/// "Provider error (401): …" or "Provider: 401: …"; never a number in the
/// body.
fn http_status(error: &str) -> Option<u16> {
    let status = |s: &str| s.parse::<u16>().ok().filter(|n| (100..600).contains(n) && s.len() == 3);
    if let Some(n) = error.get(..3).and_then(status)
        && error[3..].chars().next().is_none_or(|c| matches!(c, ' ' | '\t' | ':'))
    {
        return Some(n);
    }
    let line = error.lines().next().unwrap_or_default();
    // ASCII lowercase keeps every byte where it was.
    if let Some(at) = line.to_ascii_lowercase().find(" error (")
        && let Some(n) = line.get(at + 8..at + 11).and_then(status)
        && line.get(at + 11..at + 13) == Some("):")
        && line.get(..at).is_some_and(|name| !name.is_empty() && !name.contains([':', '(', ')']))
    {
        return Some(n);
    }
    let (name, rest) = line.split_once(": ")?;
    if name.is_empty() || name.contains(['(', ')']) {
        return None;
    }
    let (code, _) = rest.split_once(':')?;
    status(code)
}

/// A step of Pi's tool `tool`, as it begins.
pub fn step(call: &str, tool: &str, args: &J, folder: &str) -> J {
    let (verb, doing, _, what) = describe(tool, args, folder);
    let mut item = J::obj().with("id", format!("st-{call}")).with("kind", "step").with("verb", verb).with("title", doing).with("what", what.as_str()).with("state", "doing");
    if tool == "bash"
        && let Some(short) = super::super::short(&what, folder)
    {
        item.set("short", short);
    }
    if verb == "search" {
        let mut seeks = J::obj().with(if tool == "find" { "files" } else { "places" }, true).with("under", true).with("pattern", what.as_str());
        if let Some(place) = args.str("path").filter(|place| !place.is_empty()) {
            seeks.set("in", place);
        }
        item.set(crate::chat::found::SEEKS, seeks);
    }
    crate::chat::given::takes(&mut item, args);
    item
}

/// The same step once it ended, with what its tool gave.
pub fn ended(mut item: J, tool: &str, content: Option<&J>, details: Option<&J>, error: bool, folder: &str) -> J {
    let (_, _, done, _) = describe(tool, &J::Null, folder);
    item.set("title", done);
    item.set("state", if error { "failed" } else { "done" });
    // What it read is the file: its words are not the step's output.
    if tool != "read" || error {
        let said = words(content);
        output(&mut item, &said);
        if tool == "bash"
            && let Some(exit) = exit_of(&said, error)
        {
            item.set("exit", exit);
        }
    }
    // Pi's edit tells its change as a unified patch: that one, rather than
    // the one worked out before it ran (as Orca's pi/rpc/rpc-messages.ts
    // takes `details.patch`).
    if tool == "edit"
        && !error
        && let Some(patch) = details.and_then(|d| d.str("patch")).filter(|p| p.contains("\n@@"))
    {
        let diff = headed(patch, item.str("what").unwrap_or_default());
        counted(&mut item, &diff);
    }
    item
}

/// The exit code of a command, in what Pi gives of it: at the end one that is
/// not 0, and nothing of one that is. None where the command was stopped,
/// took too long or never began.
fn exit_of(said: &str, error: bool) -> Option<f64> {
    match said.trim_end().lines().next_back().and_then(|last| last.strip_prefix("Command exited with code ")) {
        Some(code) => code.trim_end_matches('.').parse().ok(),
        None => (!error).then_some(0.0),
    }
}

/// A patch whose two first lines name the file as the chat's diffs do.
fn headed(patch: &str, shown: &str) -> String {
    let body = patch.find("\n@@").map_or(patch, |at| &patch[at + 1..]);
    if shown.is_empty() {
        return patch.to_owned();
    }
    format!("--- a/{shown}\n+++ b/{shown}\n{body}")
}

/// An output, whole: what is kept of a long one the chat's program says.
pub fn output(item: &mut J, out: &str) {
    if !out.is_empty() {
        super::super::printed(item, out, crate::chat::talk::OUT_KEPT, 0.0);
    }
}

/// More of what a command prints as it runs.
pub fn prints(item: &mut J, more: &str) {
    let all = item.str("out").unwrap_or_default().to_owned() + more;
    let left = item.num("cut").unwrap_or(0.0);
    super::super::printed(item, &all, RUNS, left);
}

/// A diff on a step, and the lines it adds and takes away.
pub fn counted(item: &mut J, diff: &str) {
    let (add, del) = crate::chat::diff::counts(diff);
    item.set("add", add);
    item.set("del", del);
    item.set("diff", diff);
}

/// The verb, the titles while it runs and once done, and what it works on.
fn describe(tool: &str, args: &J, folder: &str) -> (&'static str, &'static str, &'static str, String) {
    let path = || shown(args.str("path").or_else(|| args.str("file_path")).unwrap_or_default(), folder);
    match tool {
        "read" => ("read", "Reading", "Read", path()),
        "bash" => ("run", "Running", "Ran", args.str("command").unwrap_or_default().to_owned()),
        "edit" => ("edit", "Editing", "Edited", path()),
        "write" => ("edit", "Writing", "Wrote", path()),
        "grep" => ("search", "Searching", "Searched", args.str("pattern").unwrap_or_default().to_owned()),
        "find" => ("search", "Finding", "Found", args.str("pattern").unwrap_or_default().to_owned()),
        "ls" => ("read", "Listing", "Listed", path()),
        _ => ("tool", "Using", "Used", tool.to_owned()),
    }
}

/// A path as a person reads it: in the folder, from there.
fn shown(path: &str, folder: &str) -> String {
    path.strip_prefix(folder).and_then(|p| p.strip_prefix('/')).unwrap_or(path).to_owned()
}

/// The change an edit or a write makes, unified: of the file as it is now
/// where `now` is given, else of what the tool was given alone.
pub fn change(tool: &str, args: &J, folder: &str, now: Option<&str>) -> Option<String> {
    let path = args.str("path").or_else(|| args.str("file_path"))?;
    let shown = shown(path, folder);
    match tool {
        "write" => Some(crate::chat::diff::unified(&shown, now, args.str("content")?)),
        "edit" => {
            let edits: Vec<(String, String)> = match args.get("edits") {
                Some(J::Arr(edits)) => edits.iter().map(|e| (e.str("oldText").unwrap_or_default().to_owned(), e.str("newText").unwrap_or_default().to_owned())).collect(),
                _ => vec![(args.str("oldText")?.to_owned(), args.str("newText").unwrap_or_default().to_owned())],
            };
            if edits.is_empty() {
                return None;
            }
            // The whole file with each edit made, where all are in it.
            if let Some(now) = now {
                let mut new = now.to_owned();
                let whole = edits.iter().all(|(old, text)| {
                    if old.is_empty() {
                        return false;
                    }
                    match new.find(old.as_str()) {
                        Some(at) => {
                            new.replace_range(at..at + old.len(), text);
                            true
                        }
                        None => false,
                    }
                });
                if whole {
                    return Some(crate::chat::diff::unified(&shown, Some(now), &new));
                }
            }
            Some(edits.iter().map(|(old, new)| crate::chat::diff::unified(&shown, Some(old), new)).collect())
        }
        _ => None,
    }
}

/// Where Pi keeps its own files for what runs here: its profile's home,
/// as its program is given it, else `~/.pi/agent`. None while the login shell
/// does not say.
fn agent_dir() -> Option<PathBuf> {
    let command = crate::profiles::program(crate::agents::Agent::Pi).map(|path| crate::agents::given(&path)).transpose().ok()?;
    let given = |key: &str| -> Option<String> {
        let from_command = command.as_ref().and_then(|c| c.get_envs().find(|(k, _)| *k == key).and_then(|(_, v)| v.map(|v| v.to_string_lossy().into_owned())));
        from_command.or_else(|| std::env::var(key).ok()).filter(|v| !v.is_empty())
    };
    kept_by(given)
}

/// The folder the Pi in process `pid` keeps its own in: by the variables that
/// process has, as another account's has others; the usual one where the
/// system does not tell them.
pub fn home_of(pid: crate::sys::Pid) -> Option<PathBuf> {
    kept_by(|key| variable(pid, key)).or_else(agent_dir)
}

/// Whether the Pi in process `pid`, which says that it keeps `what` in
/// `folder`, is looked for there (`file_there`).
pub fn stands(pid: crate::sys::Pid, what: &str, folder: &str) -> bool {
    let known = if what == "--agent-dir" { home_of(pid) } else { variable(pid, SESSIONS).map(PathBuf::from) };
    known.is_some_and(|known| known == Path::new(folder))
}

fn variable(pid: crate::sys::Pid, key: &str) -> Option<String> {
    crate::sys::variable(pid, key)?.into_string().ok().filter(|value| !value.is_empty())
}

/// Pi's own folder, by the variables it is `given`.
fn kept_by(given: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let home = given("HOME")?;
    let dir = match given("PI_CODING_AGENT_DIR") {
        Some(dir) if dir == "~" => PathBuf::from(&home),
        Some(dir) if dir.starts_with("~/") => Path::new(&home).join(&dir[2..]),
        Some(dir) => PathBuf::from(dir),
        None => Path::new(&home).join(".pi").join("agent"),
    };
    dir.is_absolute().then_some(dir)
}

/// The folder a Pi that keeps its own in `home` keeps the conversations of
/// `folder` in, unless it was `given` another for all.
fn sessions_of(folder: &str, home: Option<PathBuf>, given: Option<String>) -> Option<PathBuf> {
    if let Some(dir) = given.filter(|d| d.starts_with('/')) {
        return Some(PathBuf::from(dir));
    }
    let safe = format!("--{}--", folder.trim_start_matches(['/', '\\']).replace(['/', '\\', ':'], "-"));
    Some(home?.join("sessions").join(safe))
}

/// What says where all conversations are kept, in place of Pi's own folder.
const SESSIONS: &str = "PI_CODING_AGENT_SESSION_DIR";

/// Pi's file of conversation `session`, begun in `folder`.
pub fn file_of(session: &str, folder: &str) -> Option<PathBuf> {
    file_in(sessions_of(folder, agent_dir(), std::env::var(SESSIONS).ok())?, session)
}

/// The same where the Pi in process `pid` keeps its own.
pub fn file_there(pid: crate::sys::Pid, session: &str, folder: &str) -> Option<PathBuf> {
    file_in(sessions_of(folder, home_of(pid), variable(pid, SESSIONS))?, session)
}

/// The file of conversation `session` in `dir`, or in a folder beside it.
pub(super) fn file_in(dir: PathBuf, session: &str) -> Option<PathBuf> {
    if session.is_empty() {
        return None;
    }
    let end = format!("_{session}.jsonl");
    let named = |p: &Path| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(&end)) && p.is_file();
    if let Some(found) = std::fs::read_dir(&dir).ok().and_then(|all| all.flatten().map(|d| d.path()).find(|p| named(p))) {
        return Some(found);
    }
    // Pi named the folder otherwise (a link on the way to it): its id is
    // its own in every folder of sessions.
    let all = dir.parent()?;
    std::fs::read_dir(all).ok()?.flatten().take(2000).filter_map(|d| std::fs::read_dir(d.path()).ok()).find_map(|files| files.flatten().take(20_000).map(|d| d.path()).find(|p| named(p)))
}

/// The model a conversation in `file` was worked with last, as Pi names one,
/// and how hard it thought.
pub(super) fn worked_with(file: &Path) -> [Option<String>; 2] {
    let [mut model, mut level] = [None, None];
    let Ok(text) = std::fs::read(file) else { return [model, level] };
    let says = |line: &[u8], kind: &[u8]| line.windows(kind.len()).any(|part| part == kind);
    for line in text.rsplit(|byte| *byte == b'\n') {
        if model.is_some() && level.is_some() {
            break;
        }
        let (of_model, of_level) = (model.is_none() && says(line, b"model_change"), level.is_none() && says(line, b"thinking_level_change"));
        let Some(entry) = (of_model || of_level).then(|| row(line)).flatten() else { continue };
        match entry.str("type") {
            Some("model_change") if model.is_none() => model = entry.str("provider").zip(entry.str("modelId")).map(|(provider, model)| format!("{provider}/{model}")),
            Some("thinking_level_change") if level.is_none() => level = entry.str("thinkingLevel").map(str::to_owned),
            _ => {}
        }
    }
    [model, level]
}

/// A line of the file, as what it says.
pub(super) fn row(line: &[u8]) -> Option<J> {
    std::str::from_utf8(line).ok().and_then(J::parse_agent)
}

/// The rows of a file as the tree they are.
#[derive(Debug, Default)]
struct Rows {
    /// Each row by its id: the one it follows, and where its line begins.
    all: HashMap<String, (Option<String>, u64)>,
    /// Where the conversation ends.
    end: Option<String>,
}

impl Rows {
    /// Takes in the row `entry` that begins at `at`: the conversation ends
    /// with it now. Whether it goes on from where it ended before.
    fn add(&mut self, entry: &J, at: u64) -> bool {
        let Some(id) = entry.str("id").filter(|id| !id.is_empty() && entry.str("type") != Some("session")) else { return true };
        // A row that does not say what it follows, as in a file of long ago,
        // follows the one before.
        let follows = entry.get("parentId").map_or_else(|| self.end.clone(), |parent| parent.as_str().map(str::to_owned));
        // The first read from a point on goes on from what was before that.
        let goes_on = follows == self.end || self.all.is_empty();
        self.all.insert(id.to_owned(), (follows, at));
        self.end = Some(id.to_owned());
        goes_on
    }

    /// Where the lines begin that are on the way to the end.
    fn way(&self) -> HashSet<u64> {
        let (mut way, mut next) = (HashSet::new(), self.end.as_ref());
        while let Some((follows, at)) = next.and_then(|id| self.all.get(id)) {
            // A row that follows itself, however far round, ends the way.
            if !way.insert(*at) {
                break;
            }
            next = follows.as_ref();
        }
        way
    }
}

/// Reads a file as it grows, a line at a time.
#[derive(Debug, Default)]
pub struct Grow {
    pub path: Option<PathBuf>,
    file: Option<u64>,
    pub read: u64,
    partial: Vec<u8>,
    rows: Rows,
}

impl Grow {
    /// From byte `read` of the file at `path` on.
    pub fn at(path: Option<PathBuf>, read: u64) -> Grow {
        Grow { path, read, ..Grow::default() }
    }

    /// Reads what the file has that was not read: anew if another file took
    /// its place or it is shorter, or if the conversation goes on from
    /// another point of it. Whether it was read anew: `said` has all of it
    /// then.
    pub fn grow(&mut self, said: &mut Said, folder: &str) -> bool {
        use std::os::unix::fs::MetadataExt;
        let Some(path) = self.path.clone() else { return false };
        let Ok(mut file) = std::fs::File::open(&path) else { return false };
        let Ok(meta) = file.metadata() else { return false };
        let identity = meta.ino() ^ (meta.dev() << 32);
        let mut anew = false;
        if self.file.is_some_and(|f| f != identity) || meta.len() < self.read {
            *said = Said::new(folder);
            self.read = 0;
            self.partial.clear();
            self.rows = Rows::default();
            anew = true;
        }
        self.file = Some(identity);
        if meta.len() == self.read || file.seek(SeekFrom::Start(self.read)).is_err() {
            return anew;
        }
        let begins = self.read - self.partial.len() as u64;
        let book = Book::new(&path, &meta);
        let mut elsewhere = false;
        let (rows, partial) = (&mut self.rows, &mut self.partial);
        self.read += lines(&mut file, begins, partial, |at, line| {
            let Some(entry) = row(line) else { return };
            elsewhere |= !rows.add(&entry, at);
            if !elsewhere {
                said.lean = at + line.len() as u64 + KEPT < meta.len();
                said.here = Some((book.clone(), at, line.len()));
                said.row(&entry);
            } else if entry.str("type") == Some("session_info") {
                // Its name is that of the whole file.
                said.row(&entry);
            }
        });
        if elsewhere {
            self.along(said, folder, &book, &mut file, meta.len());
        }
        anew || elsewhere
    }

    /// The conversation ends at row `end` of the file now, or before its
    /// first with none: Pi itself says so, which writes it down with the next
    /// row only. Whether that is news, and `said` was read anew.
    pub fn ends(&mut self, end: Option<&str>, said: &mut Said, folder: &str) -> bool {
        if self.rows.end.as_deref() == end || end.is_some_and(|end| !self.rows.all.contains_key(end)) {
            return false;
        }
        let Some(path) = self.path.clone() else { return false };
        let Ok(mut file) = std::fs::File::open(&path) else { return false };
        let Ok(meta) = file.metadata() else { return false };
        self.rows.end = end.map(str::to_owned);
        self.along(said, folder, &Book::new(&path, &meta), &mut file, meta.len());
        true
    }

    /// How many rows were read.
    pub fn rows(&self) -> usize {
        self.rows.all.len()
    }

    /// The row the conversation ends at.
    pub fn end(&self) -> Option<&str> {
        self.rows.end.as_deref()
    }

    /// Reads anew what is on the way to where the conversation ends.
    fn along(&self, said: &mut Said, folder: &str, book: &Book, file: &mut std::fs::File, size: u64) {
        let title = said.title.take();
        *said = Said { title, ..Said::new(folder) };
        let way = self.rows.way();
        // From a point on, as far as it was read from there.
        let from = way.iter().min().copied().unwrap_or(self.read);
        if file.seek(SeekFrom::Start(from)).is_err() {
            return;
        }
        let mut file = file.take(self.read - from);
        lines(&mut file, from, &mut Vec::new(), |at, line| {
            if way.contains(&at)
                && let Some(entry) = row(line)
            {
                said.lean = at + line.len() as u64 + KEPT < size;
                said.here = Some((book.clone(), at, line.len()));
                said.row(&entry);
            }
        });
    }
}

/// Gives `each` every line of `file` that is whole, with where it begins:
/// the first at `begins`, whose beginning `partial` has already. What is
/// left of the last waits in `partial`. How much was read.
pub(super) fn lines(file: &mut impl Read, begins: u64, partial: &mut Vec<u8>, mut each: impl FnMut(u64, &[u8])) -> u64 {
    let (mut at, mut all) = (begins, 0);
    let mut buffer = vec![0u8; CHUNK];
    loop {
        let Ok(n) = file.read(&mut buffer) else { return all };
        if n == 0 {
            return all;
        }
        all += n as u64;
        let mut start = 0;
        for end in buffer[..n].iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(at, _)| at) {
            let line = if partial.is_empty() {
                &buffer[start..end]
            } else {
                partial.extend_from_slice(&buffer[start..end]);
                partial.as_slice()
            };
            each(at, line);
            at += line.len() as u64 + 1;
            partial.clear();
            start = end + 1;
        }
        partial.extend_from_slice(&buffer[start..n]);
    }
}

/// What the file of conversation `session` says from byte `from` on, as
/// items, its last turn ended: whoever reads it so goes on with it in a
/// process of its own.
pub fn said_from(path: &Path, from: u64, folder: &str) -> Vec<J> {
    let mut said = Said::new(folder);
    let mut grow = Grow::at(Some(path.to_owned()), from);
    grow.grow(&mut said, folder);
    said.rests(f64::INFINITY);
    said.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_says_which_model_it_was_worked_with_last() {
        let file = std::env::temp_dir().join(format!("moonship-worked-{}.jsonl", std::process::id()));
        let says = |rows: &[&str]| {
            std::fs::write(&file, rows.join("\n")).unwrap();
            worked_with(&file).map(Option::unwrap_or_default)
        };
        let (model, level) = (|name: &str| format!(r#"{{"type":"model_change","id":"a","provider":"stand","modelId":"{name}"}}"#), |level: &str| format!(r#"{{"type":"thinking_level_change","id":"b","thinkingLevel":"{level}"}}"#));
        assert_eq!(says(&[]), ["", ""]);
        assert_eq!(says(&[&model("neon"), &level("low"), r#"{"type":"message","message":{"role":"user","content":"a model_change, I said"}}"#, &model("argon"), &level("high"), "{ half"]), ["stand/argon", "high"]);
        assert_eq!(says(&[&model("neon")]), ["stand/neon", ""]);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(worked_with(&file), [None, None]);
    }

    #[test]
    fn a_sign_in_is_told_from_pis_own_words_and_any_text_is_read_without_a_fall() {
        for (said, out) in [
            ("No API key found for the selected model.\n\nUse /login to log into a provider.", true),
            ("Authentication failed for anthropic. Run '/login anthropic' to sign in again.", true),
            ("OAuth refresh failed for openai-codex: invalid_grant", true),
            ("OAuth refresh failed for openai-codex: the refresh token has expired", true),
            ("OAuth refresh failed for openai-codex: 401 fetch failed", false),
            ("401 Unauthorized", true),
            ("Anthropic error (401): bad key", true),
            ("openai: 401: no", true),
            ("The model said 401 times", false),
            ("İİİ error (401): x", true),
            ("ı error (", false),
            ("", false),
            ("4", false),
            ("é401", false),
        ] {
            assert_eq!(signed_out(said), out, "{said}");
        }
        let out = failed("No API key found for the selected model.\n\nUse /login. See:\n  /docs", None);
        assert_eq!((out.kind, out.text.as_str(), out.more.as_deref()), (Kind::SignIn, "Pi is not signed in to the provider of this model.", Some("No API key found for the selected model.")));
        assert_eq!(failed("401 Unauthorized", Some("openai-codex")).text, "Pi is not signed in to OpenAI.");
    }

    #[test]
    fn a_failure_is_told_by_the_status_its_provider_answered() {
        let quota = r#"429: {"message":"You exceeded your current quota.","type":"insufficient_quota","param":null,"code":"insufficient_quota"}"#;
        for (said, provider, kind, text, more) in [
            (quota, Some("openai"), Kind::Credit, "This account has no credit left.", Some("You exceeded your current quota.")),
            (r#"429: {"message":"Slow down"}"#, Some("openai"), Kind::Busy, "OpenAI’s service takes no more requests at the moment.", Some("Slow down")),
            (r#"529 {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#, None, Kind::Busy, "The model’s service takes no more requests at the moment.", Some("Overloaded")),
            (r#"503: {"message":"Down"}"#, Some("xai"), Kind::Server, "xAI’s service failed (503).", Some("Down")),
            (r#"400 {"error":"bad"}"#, Some("lab"), Kind::Refused, "lab’s service refused this request: bad.", None),
            ("The network is down.", Some("openai"), Kind::Other, "Pi could not finish this turn: The network is down.", None),
        ] {
            let told = failed(said, provider);
            assert_eq!((told.kind, told.text.as_str(), told.more.as_deref()), (kind, text, more), "{said}");
        }
    }

    #[test]
    fn a_providers_answer_is_its_own_sentence_never_its_json() {
        let quota = r#"429: {"message":"You exceeded your current quota, please check your plan and billing\ndetails.","type":"insufficient_quota","param":null,"code":"insufficient_quota"}"#;
        assert_eq!(sentence(quota, Some("openai")), "OpenAI: You exceeded your current quota, please check your plan and billing details.");
        assert_eq!(sentence(r#"529 {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#, None), "Overloaded");
        assert_eq!(sentence(r#"400 {"error":"bad"}"#, Some("lab")), "lab: bad");
        assert_eq!(sentence(r#"500: {"code":7}"#, None), "It refused the request.");
        assert_eq!(sentence(r#"429: {"message":"Cut short, as it came"#, None), "Cut short, as it came");
        assert_eq!(sentence("The network is down.", Some("openai")), "The network is down.");
        // Braces in plain words are words: nothing is cut.
        for plain in ["Could not read {config}: no such file", "Use {} here", "Expected {a} or {b", r#"Unknown option {"x": 1} in the line"#] {
            assert_eq!(sentence(plain, Some("openai")), plain);
        }
        assert_eq!(sentence(r#"Template {x} failed: 400 {"message":"bad"}"#, None), "bad");
        assert_eq!(sentence(r#"Provider failed: {"code":7}"#, None), "Provider failed");
    }

    #[test]
    fn of_a_step_whose_output_is_let_go_it_is_told_that_there_was_more() {
        let mut said = Said::new("/tmp/orbit");
        said.lean = true;
        let entry = |id: &str, message: &str| format!(r#"{{"type":"message","id":"{id}","parentId":null,"timestamp":"2026-12-16T23:13:13.000Z","message":{message}}}"#);
        for line in [
            entry("e1", r#"{"role":"user","content":"Keep it"}"#),
            entry("e2", r#"{"role":"assistant","content":[{"type":"toolCall","id":"c1","name":"bash","arguments":{"command":"git commit -qam Retry"}}],"stopReason":"toolUse"}"#),
            entry("e3", r#"{"role":"toolResult","toolCallId":"c1","toolName":"bash","content":[{"type":"text","text":"42 passed in 1.20s"}],"isError":false}"#),
        ] {
            said.line(line.as_bytes());
        }
        let items = said.take();
        let step = items.iter().rfind(|item| item.str("id") == Some("st-c1")).unwrap_or_else(|| panic!("{items:?}"));
        assert_eq!((step.str("out"), step.flag(crate::chat::ran::PART)), (None, true));
    }

    /// As the real Pi 1.12.0 left its file each time it was killed at its work:
    /// it writes nothing of that itself.
    #[test]
    fn a_turn_left_open_by_the_program_before_this_one_was_cut_off() {
        let entry = |id: &str, message: &str| format!(r#"{{"type":"message","id":"{id}","parentId":null,"timestamp":"2026-12-16T23:13:13.000Z","message":{message}}}"#);
        let call = |id: &str| format!(r#"{{"type":"toolCall","id":"{id}","name":"bash","arguments":{{"command":"make"}}}}"#);
        let asked = entry("e1", r#"{"role":"user","content":"Build it"}"#);
        let calls = |of: &[&str]| entry("e2", &format!(r#"{{"role":"assistant","content":[{}],"stopReason":"toolUse"}}"#, of.iter().map(|id| call(id)).collect::<Vec<_>>().join(",")));
        let result = |id: &str| entry(id, &format!(r#"{{"role":"toolResult","toolCallId":"{id}","toolName":"bash","content":[{{"type":"text","text":"built"}}],"isError":false}}"#));
        let said = |how: &str| entry("e9", &format!(r#"{{"role":"assistant","content":[{{"type":"text","text":"Built."}}],"stopReason":"{how}"}}"#));
        let at = super::super::super::claude::iso_ms("2026-12-16T23:13:13.000Z").unwrap();
        for (rows, how) in [
            (vec![asked.clone()], "unknown"),
            (vec![asked.clone(), calls(&["c1"])], "unknown"),
            (vec![asked.clone(), calls(&["c1", "c2"]), result("c1")], "unknown"),
            // An extension may have ended it there.
            (vec![asked.clone(), calls(&["c1"]), result("c1")], "done"),
            (vec![asked.clone(), calls(&["c1"]), result("c1"), said("stop")], "done"),
            (vec![asked.clone(), said("aborted")], "stopped"),
        ] {
            for (began, how) in [(at + 1.0, how), (at, if how == "unknown" { "done" } else { how })] {
                let mut read = Said::new("/tmp/orbit");
                rows.iter().for_each(|row| read.line(row.as_bytes()));
                read.rests(began);
                let items = read.take();
                assert_eq!(items.last().and_then(|turn| turn.str("end")), Some(how), "{rows:?}");
                let open = items.iter().rfind(|item| item.str("id") == Some("st-c2")).map(|step| step.str("state").unwrap().to_owned());
                assert!(open.is_none_or(|state| state == if how == "unknown" { "stopped" } else { "done" }), "{items:?}");
            }
        }
    }

    /// As Pi 1.11.0's own `bash` ends what it gives.
    #[test]
    fn the_exit_code_of_a_command_is_read_from_the_end_of_what_pi_gives() {
        let step = |out: &str, error: bool| {
            let content = J::Arr(vec![J::obj().with("type", "text").with("text", out)]);
            let item = ended(step("c1", "bash", &J::obj().with("command", "cargo test"), "/tmp/orbit"), "bash", Some(&content), None, error, "/tmp/orbit");
            (item.str("state").unwrap().to_owned(), item.num("exit"))
        };
        assert_eq!(step("1 passed", false), ("done".into(), Some(0.0)));
        assert_eq!(step("test result: FAILED.\n\nCommand exited with code 101", true), ("failed".into(), Some(101.0)));
        assert_eq!(step(&format!("{}\n\n[Showing lines 1-9 of 12. Full output: /tmp/x]\n\nCommand exited with code 1", "a\n".repeat(4000)), true).1, Some(1.0));
        // None of these says one.
        for out in ["Command aborted", "half\n\nCommand timed out after 5 seconds", "Command terminated without an exit code", "Working directory does not exist: /x"] {
            assert_eq!(step(out, true), ("failed".into(), None), "{out}");
        }
        // Another tool has none.
        assert_eq!(ended(super::step("c2", "grep", &J::obj(), "/"), "grep", Some(&J::from("a")), None, false, "/").num("exit"), None);
    }

    /// What it changed is theirs, whatever the agent did right before.
    #[test]
    fn a_line_the_person_ran_is_theirs_and_says_when() {
        let mut said = Said::new("/tmp/orbit");
        said.line(br#"{"type":"message","id":"b1","timestamp":"2026-12-19T10:00:01.500Z","message":{"role":"bashExecution","command":"git pull","output":"Fast-forward","exitCode":0,"cancelled":false}}"#);
        let items = said.take();
        let [ran] = &items[..] else { panic!("{items:?}") };
        assert_eq!((ran.str("id"), ran.str("by"), ran.num("began"), ran.str("turn")), (Some("b-b1"), Some("you"), super::super::super::claude::iso_ms("2026-12-19T10:00:01.500Z"), None), "{}", ran.text());
    }

    #[test]
    fn a_session_file_becomes_the_turns_of_a_chat_and_odd_lines_are_left() {
        let lines = [
            r#"{"type":"session","version":3,"id":"0197a4c2-1111-7000-8000-000000000001","timestamp":"2026-12-19T10:00:00.000Z","cwd":"/tmp/orbit"}"#,
            r#"{"type":"model_change","id":"a1","parentId":null,"timestamp":"2026-12-19T10:00:00.100Z","provider":"anthropic","modelId":"claude-sonnet-4"}"#,
            r#"{"type":"message","id":"a2","parentId":"a1","timestamp":"2026-12-19T10:00:01.000Z","message":{"role":"user","content":[{"type":"text","text":"Fix the list ğüşiöç"}],"timestamp":1}}"#,
            "not json",
            r#"{"type":"message","id":"a3","timestamp":"2026-12-19T10:00:02.000Z","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Look first."},{"type":"thinking","thinking":"I look at the list.","thinkingSignature":"CAQSFgoRCBIYAjgBQgluYXJyYXRpb24SAQA="},{"type":"toolCall","id":"call_1","name":"bash","arguments":{"command":"cd /tmp/orbit && ls"}}],"stopReason":"toolUse","provider":"anthropic","model":"claude-sonnet-4"}}"#,
            r#"{"type":"message","id":"a4","timestamp":"2026-12-19T10:00:03.000Z","message":{"role":"toolResult","toolCallId":"call_1","toolName":"bash","content":[{"type":"text","text":"a\nb"}],"isError":false}}"#,
            r#"{"type":"message","id":"a5","timestamp":"2026-12-19T10:00:04.000Z","message":{"role":"assistant","content":[{"type":"text","text":"Done."}],"stopReason":"stop"}}"#,
            r#"{"type":"session_info","id":"a6","timestamp":"2026-12-19T10:00:05.000Z","name":"List fix"}"#,
            r#"{"type":"message","id":"a7","timestamp":"2026-12-19T10:00:06.000Z","message":{"role":"user","content":"Again"}}"#,
            r#"{"type":"message","id":"a8","timestamp":"2026-12-19T10:00:07.000Z","message":{"role":"assistant","content":[],"stopReason":"error","errorMessage":"No API key found for anthropic.\\n\\nUse /login to log into a provider."}}"#,
            r#"{"type":"message","id":"a9","timestamp":"x","message":{"role":"toolResult","toolCallId":"nobody"}}"#,
            r#"{"type":"message","message":{"role":"user","content":"no id"}}"#,
        ];
        let mut said = Said::new("/tmp/orbit");
        for line in lines {
            said.line(line.as_bytes());
        }
        said.finish();
        let items = said.take();
        let shown: Vec<(&str, &str)> = items.iter().map(|i| (i.str("id").unwrap_or_default(), i.str("kind").unwrap_or_default())).collect();
        assert_eq!(
            shown,
            [
                ("u-a2", "user"),
                ("t-a2", "turn"),
                ("r-a3.0", "thought"),
                ("r-a3.1", "text"),
                ("st-call_1", "step"),
                ("st-call_1", "step"),
                ("r-a5.0", "text"),
                ("t-a2", "turn"),
                ("u-a7", "user"),
                ("t-a7", "turn"),
                ("r-a8-error", "note"),
                ("t-a7", "turn"),
            ]
        );
        assert_eq!(items[0].str("text"), Some("Fix the list ğüşiöç"));
        assert_eq!((items[5].str("state"), items[5].str("out"), items[5].str("short")), (Some("done"), Some("a\nb"), Some("ls")));
        assert_eq!((items[7].str("end"), items[7].num("ms")), (Some("done"), Some(3000.0)));
        assert_eq!(items[10].get("failure").and_then(|failure| failure.str("kind")), Some("signin"));
        assert_eq!(items[11].str("end"), Some("failed"));
        assert_eq!((said.model.as_deref(), said.title.as_deref()), (Some("anthropic/claude-sonnet-4"), Some("List fix")));
    }

    /// Gone back in, Pi's file grows another branch: what is said is what is
    /// on the way to its end, however it came to be there.
    #[test]
    fn a_file_that_was_gone_back_in_says_only_what_is_on_the_way_to_its_end() {
        let dir = std::env::temp_dir().join(format!("moonship-pi-tree-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tree.jsonl");
        let row = |id: &str, parent: &str, rest: &str| {
            let parent = if parent.is_empty() { "null".to_owned() } else { format!("\"{parent}\"") };
            format!("{{\"id\":\"{id}\",\"parentId\":{parent},\"timestamp\":\"2026-12-19T10:00:00.000Z\",{rest}}}\n")
        };
        let user = |id: &str, parent: &str, text: &str| row(id, parent, &format!(r#""type":"message","message":{{"role":"user","content":"{text}"}}"#));
        let answer = |id: &str, parent: &str, text: &str| row(id, parent, &format!(r#""type":"message","message":{{"role":"assistant","content":[{{"type":"text","text":"{text}"}}],"stopReason":"stop"}}"#));
        let moved = |id: &str, parent: &str, did: &str| row(id, parent, &format!(r#""type":"custom","customType":"moonship","data":{{"did":"{did}","to":"a3"}}"#));
        let words = |items: &[J]| -> Vec<String> { items.iter().filter_map(|item| item.str("text").map(str::to_owned)).collect() };
        let write = |all: &[String]| std::fs::write(&path, all.concat()).unwrap();
        let head = "{\"type\":\"session\",\"version\":3,\"id\":\"s\",\"cwd\":\"/tmp/orbit\"}\n".to_owned();
        let mut all = vec![head, user("a1", "", "one"), answer("a2", "a1", "first"), user("a3", "a2", "two"), answer("a4", "a3", "second")];
        write(&all);
        let (mut said, mut grow) = (Said::new("/tmp/orbit"), Grow::at(Some(path.clone()), 0));
        assert!(!grow.grow(&mut said, "/tmp/orbit"));
        assert_eq!(words(&said.take()), ["one", "first", "two", "second"]);
        assert!(said.moved.is_none() && grow.rows() == 4);
        // Before the second message: the row that says so follows the first
        // answer.
        all.push(moved("a5", "a2", "back"));
        write(&all);
        assert!(grow.grow(&mut said, "/tmp/orbit"));
        assert_eq!(words(&said.take()), ["one", "first"]);
        assert_eq!(said.moved, Some(Moved::Back("a3".into())));
        // What is said now goes on from there, in one line.
        all.extend([user("a6", "a5", "three"), answer("a7", "a6", "third")]);
        write(&all);
        assert!(!grow.grow(&mut said, "/tmp/orbit"));
        assert_eq!(words(&said.take()), ["three", "third"]);
        assert_eq!(said.moved, None);
        // The person goes to the other branch: Pi says where it ends, and
        // writes it down with the next row.
        assert!(!grow.ends(Some("a7"), &mut said, "/tmp/orbit") && !grow.ends(Some("nowhere"), &mut said, "/tmp/orbit"));
        assert!(grow.ends(Some("a4"), &mut said, "/tmp/orbit"));
        assert_eq!(words(&said.take()), ["one", "first", "two", "second"]);
        all.push(user("a8", "a4", "four"));
        write(&all);
        assert!(!grow.grow(&mut said, "/tmp/orbit"));
        assert_eq!(words(&said.take()), ["four"]);
        // Before the first message there is nothing.
        assert!(grow.ends(None, &mut said, "/tmp/orbit"));
        assert!(words(&said.take()).is_empty());
        // Read whole, as a chat takes it up, and from a point on.
        assert_eq!(words(&said_from(&path, 0, "/tmp/orbit")), ["one", "first", "two", "second", "four"]);
        let at = |rows: usize| all[..rows].iter().map(String::len).sum::<usize>() as u64;
        assert_eq!(words(&said_from(&path, at(8), "/tmp/orbit")), ["four"]);
        assert_eq!(words(&said_from(&path, at(6), "/tmp/orbit")), ["four"]);
        assert_eq!(words(&said_from(&path, at(3), "/tmp/orbit")), ["two", "second", "four"]);
        // Undone: the row that says so follows what was left.
        all.extend([moved("b1", "a2", "back"), moved("b2", "a8", "undo")]);
        write(&all);
        let mut said = Said::new("/tmp/orbit");
        Grow::at(Some(path.clone()), 0).grow(&mut said, "/tmp/orbit");
        assert_eq!(words(&said.take()), ["one", "first", "two", "second", "four"]);
        assert_eq!(said.moved, Some(Moved::Undone));
        // Rows that follow each other in a ring end somewhere.
        write(&[user("c1", "c2", "x"), user("c2", "c1", "y"), user("c1", "c2", "z")]);
        assert!(words(&said_from(&path, 0, "/tmp/orbit")).len() <= 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_edit_is_shown_as_the_change_of_its_file_where_the_file_is_known() {
        let args = J::parse(r#"{"path":"/tmp/orbit/a.txt","edits":[{"oldText":"two","newText":"deux"}]}"#).unwrap();
        let whole = change("edit", &args, "/tmp/orbit", Some("one\ntwo\nthree\n")).unwrap();
        assert!(whole.contains("-two") && whole.contains("+deux") && whole.contains("a/a.txt"), "{whole}");
        // Not in the file as it is: what the tool was given.
        let given = change("edit", &args, "/tmp/orbit", Some("one\n")).unwrap();
        assert!(given.contains("-two") && given.contains("+deux"), "{given}");
        assert!(change("edit", &J::parse(r#"{"path":"a","edits":[]}"#).unwrap(), "/", None).is_none());
        // A line that looks like one that names a file counts, too.
        let args = J::parse(r#"{"path":"/tmp/orbit/q.sql","edits":[{"oldText":"-- so","newText":"++i;"}]}"#).unwrap();
        let mut item = J::obj();
        counted(&mut item, &change("edit", &args, "/tmp/orbit", Some("-- so\n")).unwrap());
        assert_eq!((item.num("add"), item.num("del")), (Some(1.0), Some(1.0)));
    }

    /// A long file it wrote, and all that a tool printed: a client is told a
    /// part of them, and has the rest once it asks.
    #[test]
    fn a_step_keeps_all_that_was_changed_and_printed() {
        let text = (1..=9000).map(|n| format!("line {n}\n")).collect::<String>();
        let args = J::obj().with("path", "/tmp/orbit/a.txt").with("content", text.as_str());
        let diff = change("write", &args, "/tmp/orbit", None).unwrap();
        let mut item = J::obj().with("kind", "step").with("id", "s");
        counted(&mut item, &diff);
        assert_eq!((item.num("add"), item.str("diff")), (Some(9000.0), Some(diff.as_str())));
        assert!(crate::chat::talk::wire(&item).str("diff").unwrap().len() <= crate::chat::talk::DIFF_SHOWN);
        output(&mut item, &text);
        assert_eq!((item.str("out"), item.num("cut")), (Some(text.as_str()), None));
        // One that runs keeps its last part, and says how much came before.
        let mut runs = J::obj();
        for _ in 0..9000 {
            prints(&mut runs, "şimdi bir satır daha\n");
        }
        let (out, cut) = (runs.str("out").unwrap(), runs.num("cut").unwrap());
        assert!(out.len() <= RUNS && out.len() + 4 > RUNS && out.len() as f64 + cut == "şimdi bir satır daha\n".len() as f64 * 9000.0);
    }
}
