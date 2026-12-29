//! What the chat's panels ask of Codex (0.29), through its app-server as
//! Codex's own program asks it (`codex-rs/app-server-protocol`, v2):
//! `mcpServerStatus/list`, `mcpServer/oauth/login` with
//! `mcpServer/oauthLogin/completed`, `config/mcpServer/reload`,
//! `thread/shellCommand` for a line that begins with `!`, `review/start`,
//! `thread/backgroundTerminals/clean`; and `/init` with Codex's own words.

use super::{For, GONE, Joined};
use crate::chat::drive::Event;
use crate::chat::js::J;
use crate::mcp_list::signing;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// What Codex's `/init` asks, word for word: Codex's
/// `codex-rs/tui/assets/prompt_for_init_command.md` (Apache-2.0).
pub(super) const INIT: &str = include_str!("init.md");

/// A sign-in to one of Codex's servers, which a panel began.
#[derive(Debug, Default)]
pub(super) struct SignIn {
    /// The server, and the address the person's browser opens for it.
    at: Option<(String, String)>,
    /// The panel's request that waits for its end, once the person pasted
    /// where the browser ended.
    key: Option<String>,
    /// That address, while it is opened here: Codex hears it only on its own
    /// computer.
    opens: Option<Receiver<Result<(), String>>>,
}

impl SignIn {
    pub(super) fn wake(&self) -> Option<Instant> {
        self.opens.as_ref().map(|_| Instant::now() + Duration::from_millis(50))
    }
}

impl Joined {
    /// A request of the chat's panels.
    pub(super) fn panel_asks(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        // One whose server is not found yet: that is looked for, as for a
        // message, and what is asked waits for it.
        if self.away.is_none()
            && self.socket.is_none()
            && let Some(own) = self.own_mut()
        {
            if !own.gate.open() {
                return Err(own.gate.closed());
            }
            own.find();
            if own.finding() {
                own.asked.push((key.to_owned(), what.to_owned(), request.clone()));
                return Ok(None);
            }
        }
        if self.away.is_some() || self.socket.is_none() {
            return Err(GONE.into());
        }
        let thread = || J::obj().with("threadId", self.session.as_str());
        match (what, request.str("at").unwrap_or_default()) {
            ("look", "mcp") => {
                let mut params = J::obj().with("detail", "toolsAndAuthOnly").with("limit", 100.0);
                if !self.session.is_empty() {
                    params.set("threadId", self.session.as_str());
                }
                self.call("mcpServerStatus/list", params, For::Look(key.to_owned(), "mcp"));
            }
            ("look", "status") => return Ok(Some(self.status())),
            ("mcp", _) => {
                let server = request.str("server").filter(|s| !s.is_empty()).ok_or("Name the server.")?.to_owned();
                match request.str("act").unwrap_or_default() {
                    "signin" => {
                        self.sign_in = SignIn { at: Some((server.clone(), String::new())), ..SignIn::default() };
                        let mut params = J::obj().with("name", server);
                        if !self.session.is_empty() {
                            params.set("threadId", self.session.as_str());
                        }
                        self.call("mcpServer/oauth/login", params, For::Look(key.to_owned(), "signin"));
                    }
                    // Where the browser ended on another computer than Codex's.
                    "finish" => {
                        let url = self.sign_in.at.as_ref().filter(|(known, url)| *known == server && !url.is_empty()).map(|(_, url)| url.clone()).ok_or(signing::NOT_FINISHED)?;
                        let address = signing::pasted(&url, request.str("address").unwrap_or_default())?;
                        let (tell, heard) = mpsc::channel();
                        std::thread::spawn(move || {
                            let _ = tell.send(signing::opened_here(&url, &address));
                        });
                        self.sign_in.key = Some(key.to_owned());
                        self.sign_in.opens = Some(heard);
                    }
                    // Codex reads its servers' settings again, all at once.
                    "reconnect" => {
                        self.call("config/mcpServer/reload", J::obj(), For::Look(key.to_owned(), "reload"));
                    }
                    _ => return Err("Codex turns a server on or off in its config.toml.".into()),
                }
            }
            ("shell", _) => {
                let line = request.str("command").map(str::trim).filter(|l| !l.is_empty()).ok_or("Write the command after the !.")?;
                if self.session.is_empty() {
                    return Err("Say something to Codex first: a line runs in its conversation.".into());
                }
                self.call("thread/shellCommand", thread().with("command", line), For::Look(key.to_owned(), "done"));
            }
            // As `/rename` does there: every client of it hears of it.
            ("name", _) => {
                self.call("thread/name/set", thread().with("name", request.str("text").unwrap_or_default()), For::Look(key.to_owned(), "done"));
            }
            ("review", _) => {
                if self.session.is_empty() {
                    return Err("Say something to Codex first: a review runs in its conversation.".into());
                }
                if self.active {
                    return Err("Review once it is quiet.".into());
                }
                let target = match request.str("target").unwrap_or_default() {
                    "branch" => J::obj().with("type", "baseBranch").with("branch", request.str("branch").filter(|b| !b.is_empty()).ok_or("Choose a branch.")?),
                    "commit" => {
                        let mut target = J::obj().with("type", "commit").with("sha", request.str("sha").filter(|s| !s.is_empty()).ok_or("Choose a commit.")?);
                        if let Some(title) = request.str("title") {
                            target.set("title", title);
                        }
                        target
                    }
                    "custom" => J::obj().with("type", "custom").with("instructions", request.str("instructions").map(str::trim).filter(|i| !i.is_empty()).ok_or("Write what to look at.")?),
                    _ => J::obj().with("type", "uncommittedChanges"),
                };
                self.call("review/start", thread().with("target", target), For::Look(key.to_owned(), "done"));
            }
            ("background", _) if request.flag("stop") => {
                self.call("thread/backgroundTerminals/clean", thread(), For::Look(key.to_owned(), "done"));
            }
            _ => return Err(crate::chat::asked::NOT_HERE.into()),
        }
        Ok(None)
    }

    /// Codex's answer to a request of a panel's.
    pub(super) fn answered_for_panel(&mut self, key: String, what: &'static str, result: Result<J, String>) {
        // Servers read again are answered with how they are after.
        if what == "reload" && read_again(&result) {
            let mut params = J::obj().with("detail", "toolsAndAuthOnly").with("limit", 100.0);
            if !self.session.is_empty() {
                params.set("threadId", self.session.as_str());
            }
            self.call("mcpServerStatus/list", params, For::Look(key, "mcp"));
            return;
        }
        let result = result.map(|answer| match what {
            "mcp" => mcp_servers(&answer),
            "signin" => answer.str("authorizationUrl").map_or_else(J::obj, |url| {
                if let Some((_, at)) = &mut self.sign_in.at {
                    url.clone_into(at);
                }
                let told = J::obj().with("url", url).with("waits", true).with("finish", true);
                signing::returns(url).into_iter().fold(told, |told, back| told.with("returns", back))
            }),
            _ => J::obj(),
        });
        self.events.push(Event::Answer(key, result.map_err(|why| format!("Codex says: {why}").into())));
    }

    /// Hears whether the address a person pasted reached Codex. How the
    /// sign-in ended with it Codex says itself.
    pub(super) fn hear_opened(&mut self) {
        let Some(opens) = &self.sign_in.opens else { return };
        let result = match opens.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err(signing::NOT_FINISHED.into()),
        };
        self.sign_in.opens = None;
        if let Err(why) = result
            && let Some(key) = self.sign_in.key.take()
        {
            self.events.push(Event::Answer(key, Err(why.into())));
        }
    }

    /// A sign-in to one of its servers ended: a panel that waits for it is
    /// told the servers as they are then.
    pub(super) fn sign_in_ended(&mut self, told: &J) {
        if self.sign_in.at.as_ref().is_none_or(|(server, _)| told.str("name") != Some(server)) {
            return;
        }
        let Some(key) = std::mem::take(&mut self.sign_in).key else { return };
        if told.flag("success") {
            self.answered_for_panel(key, "reload", Ok(J::obj()));
        } else {
            let why = told.str("error").and_then(|error| error.lines().map(str::trim).find(|line| !line.is_empty())).unwrap_or(signing::NOT_FINISHED);
            self.events.push(Event::Answer(key, Err(format!("Codex says: {why}").into())));
        }
    }

    fn status(&self) -> J {
        let mut status = J::obj().with("session", self.session.as_str()).with("folder", self.folder.as_str());
        if !self.model.is_empty() {
            status.set("model", self.model.as_str());
        }
        status.set("started", self.socket.is_some());
        status
    }

    /// `/init` typed in a chat with Codex: its own words go, `/init` is
    /// what the conversation shows. Codex leaves an AGENTS.md there as it is.
    pub(super) fn init(&self) -> Result<&'static str, String> {
        if std::path::Path::new(&self.folder).join("AGENTS.md").exists() {
            return Err("There is an AGENTS.md here already: Codex leaves it as it is.".into());
        }
        Ok(INIT)
    }
}

/// Whether Codex has read its servers again, by what it answered to that. As
/// one was just taken out of its list it may call that one an “invalid
/// transport”: so it says of the short conversation its screen makes a title
/// in, and every other has the new list by then. Of a list that is wrong
/// itself it says so as its servers are asked for next.
fn read_again(answer: &Result<J, String>) -> bool {
    answer.as_ref().map_or_else(|why| why.contains("invalid transport") && why.contains("mcp_servers"), |_| true)
}

/// Codex's servers as the panel shows them.
fn mcp_servers(answer: &J) -> J {
    let servers: Vec<J> = answer
        .arr("data")
        .iter()
        .filter_map(|server| {
            let name = server.str("name")?;
            let auth = server.str("authStatus").unwrap_or_default();
            let state = match server.str("runtimeStatus") {
                Some("connected") => "on",
                Some("starting") => "starting",
                Some("authenticationRequired") => "signin",
                Some("disabled") => "off",
                Some("failed" | "cancelled") => "failed",
                // Not started, or not told: by whether it may sign in.
                _ if auth == "notLoggedIn" => "signin",
                _ => "ready",
            };
            let mut row = J::obj().with("name", name).with("state", state);
            if let Some(why) = server.str("toolsError").filter(|e| !e.is_empty()) {
                row.set("why", why);
            }
            if let Some(version) = server.get("serverInfo").and_then(|i| i.str("version")) {
                row.set("version", version);
            }
            if server.str("pluginId").is_some() {
                row.set("where", "plugin");
            }
            let mut tools: Vec<J> = server
                .get("tools")
                .map(J::members)
                .unwrap_or_default()
                .iter()
                .map(|(name, tool)| J::obj().with("name", tool.str("name").unwrap_or(name)).with("about", tool.str("description").unwrap_or_default()))
                .collect();
            tools.sort_by(|a, b| a.str("name").cmp(&b.str("name")));
            row.set("tools", J::Arr(tools));
            let mut can = vec![J::from("reconnect")];
            if matches!(auth, "notLoggedIn" | "oAuth") || state == "signin" {
                can.push(J::from("signin"));
            }
            row.set("can", J::Arr(can));
            Some(row)
        })
        .collect();
    J::obj().with("servers", J::Arr(servers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_codex_tells_of_its_servers_is_read_whatever_comes() {
        let told = mcp_servers(&J::parse(r#"{"data":[{"name":"docs","runtimeStatus":"connected","authStatus":"unsupported","tools":{"search":{"name":"search","description":"Find"}}},{"name":"linear","authStatus":"notLoggedIn","tools":{}},{"name":"db","runtimeStatus":"failed","toolsError":"exit 1","tools":{}},{"tools":{}}]}"#).unwrap());
        let rows = told.arr("servers");
        assert_eq!(rows.iter().filter_map(|r| r.str("state")).collect::<Vec<_>>(), ["on", "signin", "failed"]);
        assert_eq!(rows[0].arr("tools")[0].str("name"), Some("search"));
        assert!(rows[1].arr("can").iter().any(|c| c.as_str() == Some("signin")));
        assert!(mcp_servers(&J::Null).arr("servers").is_empty());
    }

    #[test]
    fn a_server_just_taken_out_is_no_failure_of_reading_again() {
        assert!(read_again(&Ok(J::obj())));
        assert!(read_again(&Err("failed to refresh MCP servers: invalid transport\nin `mcp_servers.alpha`\n".into())));
        assert!(!read_again(&Err("failed to refresh MCP servers: failed to reload config".into())));
    }
}
