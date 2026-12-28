//! Codex, asked to sign in to a server of its own list: at the server its
//! programs share, where that runs, so that every conversation open there has
//! it at once; else at one started for this alone. It keeps the sign-in under
//! the server's name and address, and hears the browser come back on its own
//! computer only.

use super::{Asked, Begun, Found, MOST_SAID, opened_here, says, stopped, update};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::mcp_list::{Server, Tool};
use crate::sys::Pid;
use crate::usage::codex::Server as Its;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// How long its server may take for its hello, and how long for an answer, as
/// a sentence says it.
const HELLO: Duration = Duration::from_secs(20);
const LIMIT: Duration = Duration::from_secs(45);
const NO_SIGN_IN: &str = "This server offers Codex no sign-in.";
/// How long it waits for the browser, in seconds.
const WAITS: u64 = 300;
/// How many pages of its servers are looked through for the one.
const PAGES: usize = 10;

pub(super) struct Codex {
    its: Its,
    server: Server,
    asked: u64,
    /// The sign-in it began: its name for it, where it has one, and the
    /// address the browser is to open.
    login: Option<(Option<String>, String)>,
}

impl Codex {
    pub(super) fn open(command: Command, folder: &Path, server: &Server) -> Result<Codex, String> {
        let its = Its::open(command, folder, MOST_SAID, Instant::now() + HELLO, HELLO).map_err(|problem| stopped(Agent::Codex, problem))?;
        // The first number was its hello's.
        Ok(Codex { its, server: server.clone(), asked: 1, login: None })
    }

    fn ask(&mut self, method: &str, params: J, until: Instant) -> Result<J, String> {
        self.asked += 1;
        let error = match self.its.ask(self.asked, method, Some(params), until, LIMIT).map_err(|problem| stopped(Agent::Codex, problem))? {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        let words = error.str("message").unwrap_or_default();
        Err(if error.num("code") == Some(-32601.0) || words.contains("unknown variant") {
            update(Agent::Codex)
        } else if words.contains("No MCP server named") {
            format!("{} is not in Codex's own list. Turn it off for Codex and on again.", self.server.name)
        } else {
            format!("Codex could not sign in: {}.", says(&self.server, words))
        })
    }

    /// What Codex says of the server, asked anew.
    fn status(&mut self, until: Instant) -> Result<J, String> {
        let mut cursor = None;
        for _ in 0..PAGES {
            let mut params = J::obj().with("limit", 100u64).with("detail", "toolsAndAuthOnly").with("serverName", &self.server.name);
            if let Some(cursor) = cursor {
                params.set("cursor", J::Str(cursor));
            }
            let said = self.ask("mcpServerStatus/list", params, until)?;
            if let Some(found) = said.arr("data").iter().find(|server| server.str("name") == Some(&self.server.name)) {
                return Ok(found.clone());
            }
            cursor = said.str("nextCursor").map(str::to_owned);
            if cursor.is_none() {
                break;
            }
        }
        Err(format!("{} is not in Codex's own list. Turn it off for Codex and on again.", self.server.name))
    }
}

impl Asked for Codex {
    fn program(&self) -> Option<Pid> {
        self.its.program()
    }

    fn signed(&mut self, until: Instant) -> Result<Option<Found>, String> {
        let status = self.status(until)?;
        let error = status.str("toolsError").unwrap_or_default();
        match status.str("authStatus").unwrap_or_default() {
            "notLoggedIn" => Ok(None),
            // It holds a sign-in that the server no longer takes.
            "oAuth" if ["auth", "401", "log in", "login"].iter().any(|word| error.to_lowercase().contains(word)) => Ok(None),
            "oAuth" | "bearerToken" if error.is_empty() => Ok(Some(Found {
                version: status.get("serverInfo").and_then(|info| info.str("version")).unwrap_or_default().to_owned(),
                tools: {
                    let mut tools: Vec<Tool> = status.get("tools").map(J::members).unwrap_or_default().iter().map(|(name, tool)| Tool { name: tool.str("name").unwrap_or(name).to_owned(), about: tool.str("description").unwrap_or_default().to_owned(), app: String::new() }).collect();
                    // It tells them in no order.
                    tools.sort_by(|one, other| one.name.cmp(&other.name));
                    tools
                },
            })),
            "unsupported" => Err(NO_SIGN_IN.into()),
            _ => Err(format!("Codex has no connection to it: {}.", says(&self.server, error))),
        }
    }

    fn begin(&mut self, until: Instant) -> Result<Begun, String> {
        match self.signed(until) {
            Ok(Some(found)) => return Ok(Begun::Signed(found)),
            Err(why) if why == NO_SIGN_IN => return Err(why),
            // One that cannot tell how it stands may still sign in.
            Ok(None) | Err(_) => {}
        }
        let said = self.ask("mcpServer/oauth/login", J::obj().with("name", &self.server.name).with("timeoutSecs", WAITS), until)?;
        let url = said.str("authorizationUrl").filter(|url| crate::mcp_list::host(url).is_some()).ok_or("Codex did not say where to sign in.")?;
        self.login = Some((said.str("loginId").map(str::to_owned), url.to_owned()));
        Ok(Begun::Go(url.to_owned()))
    }

    fn ended(&mut self) -> Option<Result<Found, String>> {
        loop {
            let message = match self.its.heard(Instant::now(), LIMIT) {
                Ok(message) => message?,
                Err(problem) => return Some(Err(stopped(Agent::Codex, problem))),
            };
            let Some(told) = message.get("params").filter(|told| message.str("method") == Some("mcpServer/oauthLogin/completed") && told.str("name") == Some(&self.server.name)) else { continue };
            // Of two sign-ins to one server each hears of both.
            let mine = self.login.as_ref().and_then(|(id, _)| id.as_deref());
            if mine.is_some() && told.str("loginId").is_some() && told.str("loginId") != mine {
                continue;
            }
            if told.flag("success") {
                return Some(self.signed(Instant::now() + LIMIT).and_then(|found| found.ok_or_else(|| super::NOT_FINISHED.into())));
            }
            let words = told.str("error").unwrap_or_default();
            return Some(Err(if words.contains("timed out") {
                super::NOT_FINISHED.into()
            } else if words.contains("access_denied") {
                "The sign-in was refused in the browser.".into()
            } else {
                format!("Codex could not sign in: {}.", says(&self.server, words))
            }));
        }
    }

    fn came(&mut self, address: &str) -> Result<(), String> {
        let (_, url) = self.login.as_ref().ok_or(super::NOT_FINISHED)?;
        opened_here(url, address)
    }
}
