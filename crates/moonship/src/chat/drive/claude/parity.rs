//! What the chat's panels ask of Claude Code (0.29), with the control
//! requests its SDK sends, by their names on the wire (as Orca's
//! `src/main/claude/relay/claude-kept-agent-query.ts` writes them, MIT):
//! `mcp_status`, `mcp_toggle`, `mcp_reconnect`, `mcp_authenticate`,
//! `mcp_oauth_callback_url`, `get_context_usage`, `background_tasks`,
//! `set_max_thinking_tokens`. And a line that begins with `!`, run in the
//! workspace as Claude Code's own `!` runs it, its output given to Claude
//! with the next message in the words Claude Code writes it down in.

use super::{Claude, Event};
use crate::chat::drive::Driver;
use crate::chat::drive::process::Process;
use crate::chat::js::{self, J};
use crate::mcp_list::signing;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a line run in the workspace may take before it is ended.
const SHELL_TIME: Duration = Duration::from_secs(10 * 60);
/// How much of what it printed is kept and given to Claude, as Claude Code
/// cuts its commands' output.
const SHELL_KEPT: usize = 30_000;

#[derive(Debug, Default)]
pub(super) struct Parity {
    /// Control requests asked for a panel, by their request's id: the
    /// panel's key, and what was asked.
    looks: HashMap<String, (String, &'static str)>,
    /// The server whose sign-in ends with a pasted address, by the key of
    /// the panel that gave it.
    pasted: HashMap<String, String>,
    /// The servers whose sign-in was begun, by the keys that asked for it, and
    /// the page each was sent to.
    signing: HashMap<String, String>,
    pages: HashMap<String, String>,
    /// The line run in the workspace now.
    shell: Option<Shell>,
    shells: u64,
    /// What lines run since the last message printed, as Claude Code writes
    /// them down for its model: given with the next message.
    ran: Vec<String>,
    /// Of it, what went with a message that Claude has not read yet, by the
    /// message's uuid.
    pub(super) went: HashMap<String, Vec<String>>,
    /// What Claude Code said of itself: its version, the account, the
    /// sub-agents it lists, its style of answering.
    pub(super) version: Option<String>,
    account: J,
    listed: Vec<J>,
    style: Option<String>,
    /// Thinking chosen on or off; none while it is Claude's own default.
    pub(super) thinking: Option<bool>,
}

#[derive(Debug)]
struct Shell {
    id: String,
    command: String,
    began: Instant,
    process: Process,
    out: String,
    /// Bytes of output that were let go from its beginning.
    cut: usize,
    stopped: bool,
}

/// The command a person's line is, as their shell runs it, with a line end
/// after it so that its last line is read whole.
fn shell_command(line: &str, folder: &str) -> std::process::Command {
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/')).unwrap_or_else(|| "/bin/sh".into());
    let mut command = std::process::Command::new(shell);
    command.arg("-c").arg(format!("{line}\n__moonship=$?; echo; exit $__moonship")).current_dir(folder).env("PWD", folder);
    command
}

/// What Claude Code writes down of a line run with `!`, which its model
/// reads with what is said next.
fn bash_said(command: &str, out: &str, err: &str) -> String {
    format!("<bash-input>{command}</bash-input>\n<bash-stdout>{out}</bash-stdout><bash-stderr>{err}</bash-stderr>")
}

impl Claude {
    /// The words of the message `uuid` as Claude is given them: what lines
    /// run since the last said first.
    pub(super) fn with_ran(&mut self, uuid: &str, text: String) -> String {
        if self.parity.ran.is_empty() {
            return text;
        }
        let ran = std::mem::take(&mut self.parity.ran);
        let said = format!("{}\n\n{text}", ran.join("\n"));
        self.parity.went.insert(uuid.to_owned(), ran);
        said
    }

    /// Claude has the message `uuid`, or may have it: what went with it is
    /// not given once more.
    pub(super) fn ran_is_read(&mut self, uuid: &str) {
        self.parity.went.remove(uuid);
    }

    /// The message `uuid` goes another time: so does what went with it,
    /// before what was run since.
    pub(super) fn ran_comes_back(&mut self, uuid: &str) {
        if let Some(ran) = self.parity.went.remove(uuid) {
            self.parity.ran.splice(..0, ran);
        }
    }

    /// Another conversation begins: what was run in this one is not for it.
    fn forgets_what_ran(&mut self) {
        self.parity.ran.clear();
        self.parity.went.clear();
    }

    /// What `initialize` told of Claude Code that the panels show.
    pub(super) fn told_of_itself(&mut self, answer: &J) {
        self.parity.account = answer.get("account").cloned().unwrap_or_default();
        self.parity.listed = answer.arr("agents").to_vec();
        self.parity.style = answer.str("output_style").map(str::to_owned);
        // Thinking chosen before this process began holds for it too.
        if let Some(on) = self.parity.thinking {
            self.control("set_max_thinking_tokens", J::obj().with("max_thinking_tokens", if on { J::Null } else { J::from(0.0) }));
        }
    }

    /// What `system/init` tells: its version, and the sub-agents by name
    /// where `initialize` did not list them.
    pub(super) fn heard_init(&mut self, frame: &J) {
        if let Some(version) = frame.str("claude_code_version") {
            self.parity.version = Some(version.to_owned());
        }
        if self.parity.listed.is_empty() {
            self.parity.listed = frame.arr("agents").iter().filter_map(J::as_str).map(|name| J::obj().with("name", name)).collect();
        }
    }

    /// A control request for a panel: its answer goes to `key`.
    fn ask_claude(&mut self, key: &str, what: &'static str, subtype: &str, more: J) -> Result<Option<J>, String> {
        // A chat at rest starts its agent for it, as for a message.
        self.may_start()?;
        self.start()?;
        self.control(subtype, more);
        self.parity.looks.insert(format!("m{}", self.requests), (key.to_owned(), what));
        self.waits_for_servers();
        self.servers_are_due();
        Ok(None)
    }

    /// Whether one of them waits for an answer of its program.
    pub(super) fn panels_wait(&self) -> bool {
        !self.parity.looks.is_empty()
    }

    /// Whether `response` answers a request of a panel's: then it is told.
    pub(super) fn heard_for_panel(&mut self, response: &J) -> bool {
        let Some((key, what)) = response.str("request_id").and_then(|id| self.parity.looks.remove(id)) else { return false };
        let failed = response.str("subtype") == Some("error");
        // With a pasted address Claude Code is signed in, and connects only
        // once it is asked to. How that went its servers say.
        if let Some(server) = self.parity.pasted.remove(&key).filter(|_| !failed) {
            self.control("mcp_reconnect", J::obj().with("serverName", server));
            self.parity.looks.insert(format!("m{}", self.requests), (key, "pasted"));
            return true;
        }
        let result = if failed && what != "pasted" {
            Err(response.str("error").filter(|e| !e.is_empty()).map_or_else(|| "Claude Code could not do that.".to_owned(), |e| format!("Claude Code says: {e}")))
        } else {
            let answer = response.get("response").cloned().unwrap_or_default();
            // A change is answered with the servers as they are after it.
            if matches!(what, "toggle" | "reconnect" | "pasted") {
                self.control("mcp_status", J::obj());
                self.parity.looks.insert(format!("m{}", self.requests), (key, "mcp"));
                return true;
            }
            Ok(match what {
                "mcp" => mcp_servers(&answer),
                "context" => context(&answer, &self.folder, self.window),
                "signin" => {
                    let mut told = J::obj();
                    let server = self.parity.signing.remove(&key);
                    if let Some(url) = answer.str("authUrl") {
                        told.set("url", url);
                        if let Some(back) = signing::returns(url) {
                            told.set("returns", back);
                        }
                        if let Some(server) = server {
                            self.parity.pages.insert(server, url.to_owned());
                        }
                    }
                    told.set("waits", answer.get("callbackExpected").is_none_or(|c| *c != J::Bool(false)));
                    told.set("finish", true);
                    told
                }
                _ => J::obj(),
            })
        };
        self.answer_panel(key, result)
    }

    fn answer_panel(&mut self, key: String, result: Result<J, String>) -> bool {
        self.events.push(Event::Answer(key, result.map_err(Into::into)));
        true
    }

    /// The process went: what the panels wait for is told so.
    pub(super) fn panels_lost(&mut self) {
        for (_, (key, _)) in std::mem::take(&mut self.parity.looks) {
            self.parity.pasted.remove(&key);
            self.parity.signing.remove(&key);
            self.events.push(Event::Answer(key, Err("Claude Code stopped before it answered.".into())));
        }
    }

    /// The same where another process is given what is held: what the panels
    /// asked with that has its answer yet to come.
    pub(super) fn panels_lost_but_held(&mut self) {
        let held = std::mem::take(&mut self.parity.looks);
        let (held, lost) = held.into_iter().partition(|(id, _)| self.held.iter().any(|line| line.contains(&format!(r#""request_id":"{id}""#))));
        self.parity.looks = lost;
        self.panels_lost();
        self.parity.looks = held;
    }

    /// A request of the chat's panels.
    pub(super) fn panel_asks(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        match (what, request.str("at").unwrap_or_default()) {
            ("look", "mcp") => self.ask_claude(key, "mcp", "mcp_status", J::obj()),
            ("look", "context") => self.ask_claude(key, "context", "get_context_usage", J::obj().with("detail", "summary")),
            ("look", "status") => Ok(Some(self.status())),
            ("listed-agents", _) => Ok(Some(J::obj().with("agents", J::Arr(self.parity.listed.clone())))),
            ("mcp", _) => {
                let server = request.str("server").filter(|s| !s.is_empty()).ok_or("Name the server.")?.to_owned();
                match request.str("act").unwrap_or_default() {
                    "on" | "off" => self.ask_claude(key, "toggle", "mcp_toggle", J::obj().with("serverName", server).with("enabled", request.str("act") == Some("on"))),
                    "reconnect" => self.ask_claude(key, "reconnect", "mcp_reconnect", J::obj().with("serverName", server)),
                    "signin" => {
                        self.ask_claude(key, "signin", "mcp_authenticate", J::obj().with("serverName", &server))?;
                        self.parity.pages.remove(&server);
                        self.parity.signing.insert(key.to_owned(), server);
                        Ok(None)
                    }
                    "finish" => {
                        let address = request.str("address").map(str::trim).filter(|a| a.starts_with("http://") || a.starts_with("https://")).ok_or("Paste the whole address the browser ended on.")?;
                        // One that a page opened is of the sign-in that was
                        // begun, and goes nowhere else.
                        if let Some(url) = self.parity.pages.get(&server) {
                            signing::pasted(url, address)?;
                        }
                        let more = J::obj().with("serverName", &server).with("callbackUrl", address);
                        self.ask_claude(key, "finish", "mcp_oauth_callback_url", more)?;
                        self.parity.pasted.insert(key.to_owned(), server);
                        Ok(None)
                    }
                    _ => Err("Claude Code cannot do that with a server.".into()),
                }
            }
            ("background", _) => {
                // The newest command or sub-agent the turn waits for.
                let tool = self
                    .tools
                    .values()
                    .filter(|t| t.inside.is_none() && matches!(t.name.as_str(), "Bash" | "Task" | "Agent") && !self.behind.contains_key(&t.id))
                    .max_by_key(|t| t.began)
                    .map(|t| t.id.clone())
                    .ok_or("Nothing runs that can go to the background.")?;
                if !self.working {
                    return Err("Nothing runs that can go to the background.".into());
                }
                self.moves(tool, Some(key));
                Ok(None)
            }
            // Claude Code writes it down as `/rename` does, at once, also
            // while an answer runs and before anything was said.
            ("name", _) => self.ask_claude(key, "name", "rename_session", J::obj().with("title", request.str("text").unwrap_or_default()).with("source", "host")),
            ("shell", _) if request.flag("stop") => {
                let shell = self.parity.shell.as_mut().ok_or("Nothing runs.")?;
                shell.stopped = true;
                shell.process.end();
                Ok(Some(J::obj()))
            }
            ("shell", _) => self.shell(request.str("command").unwrap_or_default()).map(Some),
            _ => Err(crate::chat::asked::NOT_HERE.into()),
        }
    }

    /// Begins anew, as `/clear` does in Claude Code: another conversation
    /// at Claude's, under an id of its own; what was said stays in sight.
    pub(super) fn clear(&mut self) -> Result<(), String> {
        if self.working {
            return Err("Begin anew once it is quiet.".into());
        }
        if self.parity.shell.is_some() {
            return Err("A command of yours still runs: wait for it, or stop it.".into());
        }
        // Its work in the background would end with the conversation.
        if let Some(what) = self.behind_now() {
            return Err(format!("Claude Code still runs {what} in the background. Ask it to stop that, or close the chat."));
        }
        self.rest();
        self.guesses_no_more();
        self.leaves_copy();
        self.session = super::uuid_of(&crate::chat::journal_id());
        self.begun = false;
        self.fresh = false;
        self.tried_fresh = false;
        self.tried_resume = false;
        self.used = 0.0;
        self.forgets_what_ran();
        self.no_goal();
        self.events.push(Event::Session(self.session.clone()));
        self.events.push(Event::Chosen("begun", "no".into()));
        // The copy it was to go on in after a going back is not of this one.
        self.rewinds.was = None;
        if self.fork.take().is_some() {
            self.events.push(Event::Head(J::obj().with("fork", J::Null)));
        }
        self.events.push(Event::State(J::obj().with("context", J::Null)));
        self.note("plain", &crate::chat::talk::anew("Claude Code"), None);
        Ok(())
    }

    /// Goes on in `session`, the conversation its own program in the
    /// Terminal holds since the person began it there ("" for one where
    /// nothing was said yet): from its next message on, as `/clear` does.
    pub(super) fn take_up_session(&mut self, session: &str) -> Result<(), String> {
        if self.working || self.background || self.parity.shell.is_some() || self.behind_now().is_some() {
            return Err("Claude Code is working: stop it first.".into());
        }
        // One at rest in the conversation before goes: the next message
        // starts it in this one.
        self.rest();
        self.session = if crate::resume::uuid(session) { session.to_owned() } else { super::uuid_of(&crate::chat::journal_id()) };
        self.begun = super::transcript(&self.session).is_some();
        // A copy it was to begin as is begun, or the one it was is left.
        self.rewinds.was = None;
        if self.fork.take().is_some() {
            self.events.push(Event::Head(J::obj().with("fork", J::Null)));
        }
        self.resume = self.begun;
        self.fresh = false;
        self.tried_fresh = false;
        self.tried_resume = false;
        self.used = 0.0;
        self.forgets_what_ran();
        self.no_goal();
        self.events.push(Event::Session(self.session.clone()));
        self.events.push(Event::Chosen("begun", if self.begun { "yes" } else { "no" }.into()));
        self.events.push(Event::State(J::obj().with("context", J::Null)));
        Ok(())
    }

    /// What Claude Code runs in the background, as a person knows it: a
    /// command, a sub-agent, or how many there are.
    fn behind_now(&self) -> Option<String> {
        // Begun in the background, its result not yet come.
        let begun = self.tasks.values().filter(|t| t.behind && self.tools.contains_key(&t.tool) && !self.behind.contains_key(&t.tool)).count();
        let count = self.behind.len() + begun;
        if count == 0 {
            return self.background.then(|| "something".to_owned());
        }
        if count > 1 {
            return Some(format!("{count} things"));
        }
        let Some(step) = self.behind.values().next() else { return Some("something".into()) };
        let said = |name: &str| step.input.str(name).map(|s| s.lines().next().unwrap_or_default().chars().take(60).collect::<String>()).filter(|s| !s.trim().is_empty());
        Some(match step.name.as_str() {
            "Bash" => said("command").map_or_else(|| "a command".into(), |c| format!("`{c}`")),
            "Agent" | "Task" => said("description").map_or_else(|| "a sub-agent".into(), |d| format!("the sub-agent “{d}”")),
            _ => "something".into(),
        })
    }

    /// What `/status` shows of Claude Code: what it said of itself and
    /// what this chat holds.
    fn status(&self) -> J {
        let mut status = J::obj().with("session", self.session.as_str()).with("folder", self.folder.as_str());
        if let Some(version) = &self.parity.version {
            status.set("version", version.as_str());
        }
        let account = &self.parity.account;
        for (from, to) in [("email", "email"), ("organization", "organization"), ("subscriptionType", "plan"), ("apiKeySource", "key"), ("tokenSource", "signin")] {
            if let Some(value) = account.str(from).filter(|v| !v.is_empty()) {
                status.set(to, value);
            }
        }
        if let Some(style) = &self.parity.style {
            status.set("style", style.as_str());
        }
        status.set("started", self.process.is_some());
        status
    }

    /// Runs `line` in the chat's folder, as its step; one at a time.
    fn shell(&mut self, line: &str) -> Result<J, String> {
        let line = line.trim();
        if line.is_empty() {
            return Err("Write the command after the !.".into());
        }
        if self.parity.shell.is_some() {
            return Err("A command of yours still runs: wait for it, or stop it with Esc.".into());
        }
        let process = Process::start(shell_command(line, &self.folder), &self.chat).map_err(|e| format!("The command did not start ({e})."))?;
        let mut process = process;
        process.close_input();
        self.parity.shells += 1;
        let id = format!("shell-{}-{}", self.parity.shells, &crate::chat::journal_id()[..8]);
        let item = J::obj().with("id", id.as_str()).with("kind", "step").with("verb", "run").with("title", "Running").with("what", line).with("state", "doing").with("by", "you").with("began", js::now_ms());
        self.events.push(Event::Set(item));
        self.parity.shell = Some(Shell { id: id.clone(), command: line.to_owned(), began: Instant::now(), process, out: String::new(), cut: 0, stopped: false });
        Ok(J::obj().with("id", id))
    }

    pub(super) fn shell_fds(&self) -> Vec<std::os::fd::RawFd> {
        self.parity.shell.as_ref().map(|s| s.process.fds()).unwrap_or_default()
    }

    /// What the line run now printed on `fd`; whether it was its.
    pub(super) fn shell_ready(&mut self, fd: std::os::fd::RawFd) -> bool {
        let Some(shell) = self.parity.shell.as_mut() else { return false };
        if !shell.process.fds().contains(&fd) {
            return false;
        }
        let lines = shell.process.read(fd);
        if !lines.is_empty() {
            let mut more = lines.join("\n");
            more.push('\n');
            shell.out.push_str(&more);
            let excess = shell.out.len().saturating_sub(SHELL_KEPT);
            if excess > 0 {
                let at = (excess..=shell.out.len()).find(|&at| shell.out.is_char_boundary(at)).unwrap_or(shell.out.len());
                shell.out.drain(..at);
                shell.cut += at;
            }
            self.events.push(Event::Grow { id: shell.id.clone(), field: "out", text: more });
        }
        true
    }

    pub(super) fn shell_wake(&self) -> Option<Instant> {
        let shell = self.parity.shell.as_ref()?;
        let look = shell.process.closed().map_or(Instant::now() + Duration::from_millis(250), |_| Instant::now() + Duration::from_millis(20));
        // Once stopped, only its going is waited for.
        Some(if shell.stopped { look } else { look.min(shell.began + SHELL_TIME) })
    }

    /// Ends the line run now once it is gone: its step says how, and what
    /// it printed waits for the next message.
    pub(super) fn shell_tick(&mut self, now: Instant) {
        let Some(shell) = self.parity.shell.as_mut() else { return };
        if now >= shell.began + SHELL_TIME && !shell.stopped {
            shell.stopped = true;
            shell.process.end();
        }
        if !shell.process.gone() && !(shell.stopped && shell.process.closed().is_some()) {
            return;
        }
        let Some(shell) = self.parity.shell.take() else { return };
        let code = shell.process.status.map(|status| if status & 0x7f == 0 { (status >> 8) & 0xff } else { 128 + (status & 0x7f) });
        // The line end added after it is not its own.
        let out = shell.out.strip_suffix('\n').unwrap_or(&shell.out).to_owned();
        let err = String::from_utf8_lossy(&shell.process.said).trim_end().to_owned();
        let mut shown = out.clone();
        if !err.is_empty() {
            if !shown.is_empty() && !shown.ends_with('\n') {
                shown.push('\n');
            }
            shown.push_str(&err);
        }
        let state = if shell.stopped { "stopped" } else if code == Some(0) { "done" } else { "failed" };
        let mut item = J::obj()
            .with("id", shell.id.as_str())
            .with("kind", "step")
            .with("verb", "run")
            .with("title", if shell.stopped { "Stopped" } else { "You ran" })
            .with("what", shell.command.as_str())
            .with("state", state)
            .with("by", "you")
            .with("out", shown)
            .with("ms", shell.began.elapsed().as_millis() as f64);
        if let Some(code) = code.filter(|_| !shell.stopped) {
            item.set("exit", f64::from(code));
        }
        if shell.cut > 0 {
            item.set("cut", shell.cut);
        }
        self.events.push(Event::Set(item));
        self.parity.ran.push(bash_said(&shell.command, &out, &err));
    }
}

/// Claude Code's servers as the panel shows them: each with its state,
/// where it is set up, why it failed, and its tools.
pub(in crate::chat::drive) fn mcp_servers(answer: &J) -> J {
    let servers: Vec<J> = answer
        .arr("mcpServers")
        .iter()
        .filter_map(|server| {
            let name = server.str("name")?;
            let state = match server.str("status").unwrap_or_default() {
                "connected" => "on",
                "needs-auth" => "signin",
                "pending" => "starting",
                "disabled" => "off",
                _ => "failed",
            };
            let mut row = J::obj().with("name", name).with("state", state);
            if let Some(scope) = server.str("scope") {
                row.set("where", scope);
            }
            if let Some(error) = server.str("error").filter(|e| !e.is_empty()) {
                row.set("why", error);
            }
            if let Some(version) = server.get("serverInfo").and_then(|i| i.str("version")) {
                row.set("version", version);
            }
            let tools: Vec<J> = server.arr("tools").iter().filter_map(|t| Some(J::obj().with("name", t.str("name")?).with("about", t.str("description").unwrap_or_default()))).collect();
            row.set("tools", J::Arr(tools));
            // Claude Code's toggle works for every server it lists.
            row.set("can", J::Arr(vec![J::from("toggle"), J::from("reconnect"), J::from("signin")]));
            Some(row)
        })
        .collect();
    J::obj().with("servers", J::Arr(servers))
}

/// What fills Claude Code's context, as `/context` tells it; `holds` is how
/// much the model holds, where that is known.
pub(in crate::chat::drive) fn context(answer: &J, folder: &str, holds: Option<f64>) -> J {
    let used = answer.num("totalTokens").unwrap_or(0.0);
    let of = answer.num("rawMaxTokens").filter(|n| *n > 0.0).or(answer.num("maxTokens")).unwrap_or(0.0);
    let kinds: Vec<J> = answer
        .arr("categories")
        .iter()
        .take(40)
        .filter_map(|c| {
            let mut kind = J::obj().with("name", c.str("name")?.split_whitespace().collect::<Vec<_>>().join(" ")).with("tokens", c.num("tokens")?);
            if c.flag("isDeferred") {
                kind.set("later", true);
            }
            Some(kind)
        })
        .collect();
    let mut told = J::obj().with("used", used).with("of", of).with("kinds", J::Arr(kinds));
    if let Some(model) = answer.str("model") {
        told.set("model", model);
    }
    if answer.flag("isAutoCompactEnabled")
        && let Some(at) = answer.num("autoCompactThreshold")
    {
        told.set("compacts", at);
        super::nears::tell(&mut told, answer, holds);
    }
    let files: Vec<J> = answer
        .arr("memoryFiles")
        .iter()
        .filter_map(|f| {
            let path = f.str("path")?;
            let mut row = J::obj().with("path", path).with("shown", crate::chat::holds::shown(std::path::Path::new(path), std::path::Path::new(folder))).with("tokens", f.num("tokens").unwrap_or(0.0));
            if let Some(to) = crate::chat::holds::leads_out(std::path::Path::new(path)) {
                row.set("link", to);
            }
            Some(row)
        })
        .collect();
    if !files.is_empty() {
        told.set("files", J::Arr(files));
    }
    told
}

/// What Claude Code's own record of process `pid` says it holds now, and
/// since when, in seconds, where it says (parity): only the record of that
/// very process, which names it and was written since it was started at
/// `begun` (none another left behind with its number, which cannot be
/// another's while it runs), in a version that writes the session down at
/// all. Claude Code writes it anew within seconds of `/clear`, and takes it
/// away as its process ends. One that left its conversation to a job in
/// the background has it as that one's since, whatever it shows now.
pub(super) fn own_record(pid: crate::sys::Pid, begun: std::time::SystemTime) -> Option<super::super::Said> {
    let file = crate::claude::home_of(pid)?.join("sessions").join(format!("{pid}.json"));
    let meta = std::fs::metadata(&file).ok()?;
    // A second for a clock that writes whole seconds.
    let since = begun.checked_sub(Duration::from_secs(1)).unwrap_or(begun);
    if !meta.is_file() || meta.len() > 64 << 10 || meta.modified().ok()? < since {
        return None;
    }
    let record = J::parse(&std::fs::read_to_string(&file).ok()?)?;
    let named = record.num("pid").or_else(|| record.str("pid").and_then(|named| named.parse().ok()));
    if named != Some(f64::from(pid)) || record.str("kind") == Some("bg") {
        return None;
    }
    if let Some(job) = record.str("parkedJobId").filter(|job| !job.is_empty()) {
        return Some(super::super::Said::Away(crate::claude::background::session_of(pid, job)));
    }
    let session = record.str("sessionId").filter(|id| crate::resume::uuid(id))?.to_owned();
    // Since the session changed, or else since the process began.
    let key = if record.get("sessionSince").is_some() { "sessionSince" } else { "startedAt" };
    // Milliseconds where it is that large, else seconds.
    let seconds = |at: f64| (at.is_finite() && at > 0.0).then(|| (if at > 1e11 { at / 1000.0 } else { at }) as u64);
    let since = record.num(key).and_then(seconds).or_else(|| record.str(key).filter(|at| at.ends_with('Z')).and_then(super::iso_ms).map(|ms| ms / 1000.0).and_then(seconds));
    Some(super::super::Said::Holds(session, since))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_claude_code_tells_of_its_servers_and_context_is_read_whatever_comes() {
        let servers = mcp_servers(&J::parse(r#"{"mcpServers":[{"name":"github","status":"connected","scope":"user","tools":[{"name":"create_issue","description":"Make an issue"}]},{"name":"linear","status":"needs-auth"},{"status":"failed"},{"name":"db","status":"failed","error":"spawn ENOENT"}]}"#).unwrap());
        let rows = servers.arr("servers");
        assert_eq!(rows.iter().filter_map(|r| r.str("state")).collect::<Vec<_>>(), ["on", "signin", "failed"]);
        assert_eq!(rows[0].arr("tools")[0].str("name"), Some("create_issue"));
        assert_eq!(rows[2].str("why"), Some("spawn ENOENT"));
        // Nothing, or something else, is an empty list and no panic.
        assert!(mcp_servers(&J::parse("[1,2]").unwrap()).arr("servers").is_empty());
        let told = context(&J::parse(r#"{"totalTokens":84000,"maxTokens":200000,"categories":[{"name":"System  prompt","tokens":3000},{"name":"Free space"},{"name":"MCP tools","tokens":9000,"isDeferred":true}],"isAutoCompactEnabled":true,"autoCompactThreshold":167000}"#).unwrap(), "/p", None);
        assert_eq!((told.num("used"), told.num("of"), told.num("compacts")), (Some(84000.0), Some(200000.0), Some(167000.0)));
        assert_eq!(told.arr("kinds").iter().filter_map(|k| k.str("name")).collect::<Vec<_>>(), ["System prompt", "MCP tools"]);
        assert!(context(&J::Null, "/p", None).arr("kinds").is_empty());
    }

    #[test]
    fn a_line_run_with_a_bang_is_given_to_claude_as_claude_code_writes_it_down() {
        assert_eq!(bash_said("ls", "a\nb", ""), "<bash-input>ls</bash-input>\n<bash-stdout>a\nb</bash-stdout><bash-stderr></bash-stderr>");
    }

    /// It goes along with the next message, and with the next again where
    /// that came back unread: before what was run since.
    #[test]
    fn what_own_lines_printed_goes_along_until_claude_has_read_it() {
        let mut claude = Claude::new("0123456789abcdef0123456789abcdef", "/w", "6d9b5079-d021-4612-86e5-6ea0cd1f1b32", None, None, None);
        let goes = |claude: &mut Claude, uuid: &str, ran: &str| {
            claude.parity.ran.extend((!ran.is_empty()).then(|| ran.to_owned()));
            claude.sent.insert(uuid.into(), (uuid.into(), false));
            claude.with_ran(uuid, "Mend it".into())
        };
        let is = |claude: &mut Claude, uuid: &str, state: &str| claude.frame(&format!(r#"{{"type":"command_lifecycle","command_uuid":"{uuid}","state":"{state}"}}"#));
        assert_eq!(goes(&mut claude, "first", "one failed"), "one failed\n\nMend it");
        claude.parity.ran.push("two failed".into());
        is(&mut claude, "first", "cancelled");
        assert_eq!(goes(&mut claude, "second", ""), "one failed\ntwo failed\n\nMend it");
        // Stopped before Claude Code was ready for it.
        claude.not_sent(vec![r#"{"type":"user","uuid":"second"}"#.into()], "stopped");
        assert_eq!(goes(&mut claude, "third", ""), "one failed\ntwo failed\n\nMend it");
        for state in ["started", "cancelled"] {
            is(&mut claude, "third", state);
        }
        assert_eq!(goes(&mut claude, "fourth", ""), "Mend it");
    }
}
