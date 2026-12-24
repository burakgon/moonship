//! MCP Servers (`/mcp`): each server the agent has, whether it is
//! connected, why not, its tools, and what can be done with it where the
//! agent offers it: turn it off or on, connect again, sign in. Claude Code
//! answers with `mcp_status`, Codex with `mcpServerStatus/list`.

use super::super::panel::Do;
use super::sheet::{Kind, Line, Row, Tone, button};
use super::look;
use super::super::view::Want;
use crate::app::icons::Icon;
use crate::chat::js::J;
use std::collections::HashSet;

pub struct Mcp {
    /// "claude" or "codex", for what to say of where servers are set up.
    agent: String,
    servers: Option<Vec<J>>,
    /// The servers whose tools are shown.
    open: HashSet<String>,
    /// The server being signed in to: its sign-in page, and whether the
    /// agent waits for the address the browser ends on.
    signing: Option<(String, Option<String>, bool)>,
}

impl Mcp {
    pub fn new(agent: &str) -> Mcp {
        Mcp { agent: agent.to_owned(), servers: None, open: HashSet::new(), signing: None }
    }

    fn ask(server: &str, act: &str) -> J {
        J::obj().with("do", "mcp").with("server", server).with("act", act)
    }
}

/// A server's state in words, and its tone.
fn said(state: &str) -> (&'static str, Tone) {
    match state {
        "on" => ("Connected", Tone::Good),
        "signin" => ("Needs you to sign in", Tone::Warn),
        "starting" => ("Starting", Tone::Working),
        "off" => ("Turned off", Tone::Quiet),
        "ready" => ("Starts when it is used", Tone::Quiet),
        _ => ("Failed", Tone::Bad),
    }
}

fn place(word: &str) -> &'static str {
    match word {
        "user" => "Yours",
        "project" => "This project",
        "local" => "Yours, in this project",
        "plugin" => "A plugin",
        "managed" | "enterprise" => "Your organization",
        "claudeai" => "Claude.ai",
        "dynamic" => "Given at start",
        _ => "",
    }
}

impl Kind for Mcp {
    fn title(&self) -> String {
        "MCP Servers".into()
    }

    /// How many of its servers are connected, beside its name.
    fn said(&self) -> Option<String> {
        let servers = self.servers.as_deref().filter(|s| !s.is_empty())?;
        let on = servers.iter().filter(|s| s.str("state") == Some("on")).count();
        Some(format!("{on} of {} connected", servers.len()))
    }

    fn look(&self) -> Option<J> {
        Some(look("mcp"))
    }

    fn told(&self) -> bool {
        self.servers.is_some()
    }

    fn took(&mut self, answer: &J) {
        if answer.get("servers").is_some() {
            self.servers = Some(answer.arr("servers").to_vec());
        }
    }

    fn lines(&self) -> Vec<Line> {
        let mut lines = vec![];
        if let Some((server, url, waits)) = &self.signing {
            let mut buttons = vec![];
            if url.is_some() {
                buttons.push(button("Open Sign-in Page", "page"));
            }
            buttons.push(button("Done", "signed"));
            let say = if url.is_some() { format!("Open {server}'s sign-in page, sign in there, then press Done.") } else { format!("Sign in to {server} in your browser, then press Done.") };
            lines.push(Line::Say(say, Tone::Plain, buttons));
            if *waits {
                lines.push(Line::Say("If the browser ends on a page that does not open, paste its address here:".into(), Tone::Plain, vec![]));
                lines.push(Line::Field("The address the browser ended on".into(), "Finish".into()));
            }
        }
        let servers = self.servers.as_deref().unwrap_or_default();
        if servers.is_empty() {
            lines.push(Line::Say("No MCP servers are set up for this conversation.".into(), Tone::Plain, vec![]));
            let how = if self.agent == "codex" { "Add one under [mcp_servers] in Codex's config.toml, then press Refresh." } else { "Add one with claude mcp add in a Terminal, or in the project's .mcp.json, then press Refresh." };
            lines.push(Line::Say(how.into(), Tone::Quiet, vec![]));
            return lines;
        }
        for server in servers {
            let Some(name) = server.str("name") else { continue };
            let state = server.str("state").unwrap_or_default();
            let (words, tone) = said(state);
            let tools = server.arr("tools");
            let can = |what: &str| server.arr("can").iter().any(|c| c.as_str() == Some(what));
            let mut buttons = vec![];
            if state == "signin" && can("signin") {
                buttons.push(button("Sign In", format!("signin:{name}")));
            }
            if can("toggle") {
                buttons.push(if state == "off" { button("Turn On", format!("on:{name}")) } else { button("Turn Off", format!("off:{name}")) });
            }
            if can("reconnect") && state != "off" {
                buttons.push(button(if self.agent == "codex" { "Read Again" } else { "Reconnect" }, format!("reconnect:{name}")));
            }
            let mut under = server.str("why").unwrap_or_default().to_owned();
            if under.is_empty() {
                let from = place(server.str("where").unwrap_or_default());
                let version = server.str("version").map(|v| format!("version {v}")).unwrap_or_default();
                under = [from, version.as_str()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ");
            }
            let value = match tools.len() {
                0 => String::new(),
                1 => "1 tool".into(),
                n => format!("{n} tools"),
            };
            let open = self.open.contains(name);
            lines.push(Line::Row(Row { icon: Some(Icon::Server), dot: Some(tone), title: name.to_owned(), note: words.to_owned(), under, value, buttons, press: (!tools.is_empty()).then(|| format!("tools:{name}")), ..Row::default() }));
            if open {
                for tool in tools.iter().take(200) {
                    let Some(tool_name) = tool.str("name") else { continue };
                    lines.push(Line::Row(Row { title: tool_name.to_owned(), code: true, note: tool.str("about").unwrap_or_default().lines().next().unwrap_or_default().to_owned(), inner: true, ..Row::default() }));
                }
            }
        }
        lines
    }

    fn act(&mut self, act: &str, typed: &str) -> Vec<Do> {
        let (what, server) = act.split_once(':').unwrap_or((act, ""));
        match what {
            "tools" => {
                if !self.open.remove(server) {
                    self.open.insert(server.to_owned());
                }
                vec![]
            }
            "on" | "off" | "reconnect" => vec![Do::Ask(Self::ask(server, what))],
            "signin" => {
                self.signing = Some((server.to_owned(), None, false));
                vec![Do::Ask(Self::ask(server, "signin"))]
            }
            "page" => match self.signing.as_ref().and_then(|(_, url, _)| url.clone()) {
                Some(url) => vec![Do::Then(Box::new(move |talk| talk.wants.push(Want::SignIn(talk.terminal, url))))],
                None => vec![],
            },
            "signed" => {
                self.signing = None;
                vec![Do::Ask(look("mcp"))]
            }
            "field" => match &self.signing {
                Some((server, _, _)) if !typed.is_empty() => vec![Do::Ask(Self::ask(server, "finish").with("address", typed))],
                _ => vec![],
            },
            _ => vec![],
        }
    }

    /// No sign-in began: nothing to do in the browser.
    fn refused(&mut self, request: &J) {
        if request.str("act") == Some("signin") {
            self.signing = None;
        }
    }

    fn done(&mut self, request: &J, answer: &J) -> Option<String> {
        let server = request.str("server").unwrap_or_default().to_owned();
        match request.str("act") {
            Some("signin") => {
                let url = answer.str("url").map(str::to_owned);
                // An earlier Moonship there takes the address for Claude Code
                // alone, and does not say so.
                let waits = answer.flag("waits") && (answer.flag("finish") || self.agent == "claude");
                self.signing = Some((server, url, waits));
                // The lines at the top say what to do.
                None
            }
            Some("finish") => {
                self.signing = None;
                self.took(answer);
                Some(format!("Signed in to {server}."))
            }
            Some(act) => {
                self.took(answer);
                Some(match act {
                    "on" => format!("{server} is turned on."),
                    "off" => format!("{server} is turned off."),
                    _ => format!("{server} was connected again."),
                })
            }
            None => {
                self.took(answer);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_in_that_does_not_begin_sends_nobody_to_the_browser() {
        let mut mcp = Mcp::new("claude");
        let says = |mcp: &Mcp| mcp.lines().iter().any(|line| matches!(line, Line::Say(words, ..) if words.contains("in your browser")));
        let asked = mcp.act("signin:linear", "");
        assert!(says(&mcp));
        let [Do::Ask(request)] = &asked[..] else { panic!() };
        mcp.refused(request);
        assert!(!says(&mcp));
    }

    /// Codex takes the address only since its Moonship says so; Claude Code
    /// always did.
    #[test]
    fn the_address_of_a_sign_in_is_asked_for_where_the_agent_takes_it() {
        let field = |agent: &str, answer: &str| {
            let mut mcp = Mcp::new(agent);
            let request = mcp.act("signin:linear", "").into_iter().find_map(|asked| if let Do::Ask(request) = asked { Some(request) } else { None }).unwrap();
            mcp.done(&request, &J::parse(answer).unwrap());
            mcp.lines().iter().any(|line| matches!(line, Line::Field(..)))
        };
        assert!(field("claude", r#"{"url":"https://a.example/","waits":true}"#));
        assert!(!field("codex", r#"{"url":"https://a.example/","waits":true}"#));
        assert!(field("codex", r#"{"url":"https://a.example/","waits":true,"finish":true}"#));
        assert!(!field("claude", r#"{"waits":false,"finish":true}"#));
    }
}
