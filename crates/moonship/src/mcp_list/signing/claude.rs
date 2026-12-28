//! Claude Code, run for a sign-in alone: its own program in the profile's
//! folder, without the person's hooks and their other servers, saving no
//! session and asking no model. It is given the one server and spoken with by
//! control requests, as its SDK does. It keeps the sign-in under the server's
//! name and what it was told of it, so it is told here what its chats and its
//! Terminals are (`given::claude_entry`): else they would not be signed in.

use super::{Asked, Begun, Found, MOST_SAID, says, stopped, update};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::mcp_list::{Server, Tool, apps, given};
use crate::sys::Pid;
use crate::usage::{Problem, Run, Stop};
use std::process::Command;
use std::time::{Duration, Instant};

const QUIET: [&str; 12] = ["-p", "--verbose", "--input-format", "stream-json", "--output-format", "stream-json", "--no-session-persistence", "--tools", "", "--strict-mcp-config", "--settings", r#"{"disableAllHooks":true}"#];

/// How long a service, or the server, is waited for after a pasted address.
const SLOW: Duration = Duration::from_secs(20);

pub(super) struct Claude {
    run: Run,
    server: Server,
    asked: u32,
    /// Whether it was given the server.
    given: bool,
}

/// How the server stands with it.
enum State {
    Connected(Found),
    NeedsYou,
    Pending,
    Failed(String),
}

impl Claude {
    pub(super) fn open(mut command: Command, server: &Server) -> Result<Claude, String> {
        command.args(QUIET);
        // It keeps a note of each folder it was run in: of one, not of a new
        // one each time.
        let run = Run::start_in_root(command).map_err(|problem| stopped(Agent::Claude, problem))?.most(MOST_SAID);
        Ok(Claude { run, server: server.clone(), asked: 0, given: false })
    }

    /// Asks it `subtype`, and waits for its answer until `until`.
    fn control(&mut self, subtype: &str, more: J, until: Instant) -> Result<J, String> {
        self.asked += 1;
        let id = format!("moonship-{}", self.asked);
        let mut request = J::obj().with("subtype", subtype);
        for (name, value) in more.members() {
            request.set(name, value.clone());
        }
        self.run.say(&J::obj().with("type", "control_request").with("request_id", &id).with("request", request).text());
        loop {
            let line = match self.run.line(until) {
                Ok(line) => line,
                Err(Stop::Ended) if self.run.errors().contains("unknown option") => return Err(update(Agent::Claude)),
                Err(stop) => {
                    let title = Agent::Claude.title();
                    return Err(stopped(
                        Agent::Claude,
                        Problem::Failed(match stop {
                            Stop::Late => format!("{title} did not answer."),
                            Stop::Ended => format!("{title} ended without an answer."),
                            Stop::Much => format!("{title} said too much to be read."),
                        }),
                    ));
                }
            };
            let Some(message) = J::parse_agent(&line).filter(|message| message.str("type") == Some("control_response")) else { continue };
            let Some(answer) = message.get("response").filter(|answer| answer.str("request_id") == Some(&id)) else { continue };
            if answer.str("subtype") != Some("error") {
                return Ok(answer.get("response").cloned().unwrap_or_default());
            }
            let words = answer.str("error").unwrap_or_default();
            let unknown = words.to_lowercase().contains("unsupported control request") || words.to_lowercase().contains("unknown control request");
            return Err(if unknown { update(Agent::Claude) } else { format!("Claude Code could not sign in: {}.", says(&self.server, words)) });
        }
    }

    /// Gives it the server, which it then connects to; once.
    fn give(&mut self, until: Instant) -> Result<(), String> {
        if self.given {
            return Ok(());
        }
        self.control("initialize", J::obj().with("hooks", J::Null), until)?;
        let servers = J::obj().with(&self.server.name.clone(), given::claude_entry(&self.server));
        let said = self.control("mcp_set_servers", J::obj().with("servers", servers), until)?;
        self.given = true;
        // One it does not take at all is in none of its lists.
        let taken = said.arr("added").iter().any(|name| name.as_str() == Some(&self.server.name));
        match said.get("errors").and_then(|errors| errors.str(&self.server.name)) {
            Some(words) if !taken && words.to_lowercase().contains("polic") => Err("Your organization does not allow Claude Code this server.".into()),
            _ => Ok(()),
        }
    }

    fn state(&mut self, until: Instant) -> Result<State, String> {
        let said = self.control("mcp_status", J::obj(), until)?;
        let Some(server) = said.arr("mcpServers").iter().find(|server| server.str("name") == Some(&self.server.name)) else {
            return Ok(State::Failed("Claude Code did not take this server.".into()));
        };
        Ok(match server.str("status").unwrap_or_default() {
            "connected" => {
                let named: Vec<&J> = server.arr("tools").iter().filter(|tool| tool.str("name").is_some() && !apps::is_for_pages(tool)).collect();
                let mut tools: Vec<Tool> = named.iter().map(|tool| Tool { name: tool.str("name").unwrap_or_default().to_owned(), about: tool.str("description").unwrap_or_default().to_owned(), app: String::new() }).collect();
                let pages: Vec<(usize, String)> = named.iter().enumerate().filter_map(|(at, tool)| Some((at, apps::address(tool)?.to_owned()))).collect();
                // An earlier Claude Code tells of none and reads none.
                apps::come(&mut tools, &pages, |address| self.control("mcp_read_resource", J::obj().with("serverName", &self.server.name.clone()).with("uri", address), until).ok());
                State::Connected(Found { version: server.get("serverInfo").and_then(|info| info.str("version")).unwrap_or_default().to_owned(), tools })
            }
            "needs-auth" => State::NeedsYou,
            "pending" => State::Pending,
            _ => State::Failed(format!("Claude Code has no connection to it: {}.", says(&self.server, server.str("error").unwrap_or_default()))),
        })
    }
}

impl Asked for Claude {
    fn program(&self) -> Option<Pid> {
        Some(self.run.pid())
    }

    fn signed(&mut self, until: Instant) -> Result<Option<Found>, String> {
        self.give(until)?;
        loop {
            match self.state(until)? {
                State::Connected(found) => return Ok(Some(found)),
                State::NeedsYou => return Ok(None),
                State::Failed(why) => return Err(why),
                State::Pending => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }

    fn begin(&mut self, until: Instant) -> Result<Begun, String> {
        if let Some(found) = self.signed(until)? {
            return Ok(Begun::Signed(found));
        }
        let said = self.control("mcp_authenticate", J::obj().with("serverName", &self.server.name), until)?;
        if let Some(url) = said.str("authUrl").filter(|url| crate::mcp_list::host(url).is_some()) {
            return Ok(Begun::Go(url.to_owned()));
        }
        // It may have had all it needs without the person.
        self.signed(until)?.map(Begun::Signed).ok_or_else(|| "Claude Code did not say where to sign in.".into())
    }

    fn ended(&mut self) -> Option<Result<Found, String>> {
        match self.state(Instant::now() + Duration::from_secs(10)) {
            Ok(State::Connected(found)) => Some(Ok(found)),
            Ok(State::NeedsYou | State::Pending) => None,
            Ok(State::Failed(why)) | Err(why) => Some(Err(why)),
        }
    }

    fn came(&mut self, address: &str) -> Result<(), String> {
        let server = J::obj().with("serverName", &self.server.name);
        self.control("mcp_oauth_callback_url", server.clone().with("callbackUrl", address), Instant::now() + SLOW)?;
        // It has the sign-in by then, and connects only once it is asked to,
        // unlike after a browser that came back to it. How that went its
        // state says.
        let _ = self.control("mcp_reconnect", server, Instant::now() + SLOW);
        Ok(())
    }
}
