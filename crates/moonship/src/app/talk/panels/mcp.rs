//! MCP Servers (`/mcp`): each server the agent has, whether it is
//! connected, why not, its tools, and what can be done with it where the
//! agent offers it: turn it off or on, connect again, sign in. Claude Code
//! answers with `mcp_status`, Codex with `mcpServerStatus/list`. Of any other
//! agent, which tells a chat no state, the servers it is given are shown and
//! where to see how they stand. One of the person's list leads to it there.

use super::super::panel::Do;
use super::super::view::Want;
use super::look;
use super::sheet::{Kind, Line, Row, Tone, button};
use crate::app::icons::Icon;
use crate::chat::js::J;
use std::collections::HashSet;

/// A server being signed in to.
struct Signing {
    server: String,
    /// Its sign-in page.
    url: Option<String>,
    /// Whether the agent takes the address the browser ends on.
    finish: bool,
}

pub struct Mcp {
    /// "claude" or "codex", for what each of them has for a server.
    agent: String,
    /// Its name.
    name: String,
    servers: Option<Vec<J>>,
    /// The list's servers for it that the chat has not yet, beside those with
    /// a state.
    soon: Vec<J>,
    /// Of an agent that tells a chat no state: what its Terminal shows it by,
    /// empty where nothing does.
    tells: Option<String>,
    /// What is said under the servers, as why one of the list is not there.
    notes: Vec<(String, Tone)>,
    /// The servers whose tools are shown.
    open: HashSet<String>,
    signing: Option<Signing>,
}

impl Mcp {
    pub fn new(agent: &str, name: &str) -> Mcp {
        Mcp { agent: agent.to_owned(), name: name.to_owned(), servers: None, soon: vec![], tells: None, notes: vec![], open: HashSet::new(), signing: None }
    }

    fn ask(server: &str, act: &str) -> J {
        J::obj().with("do", "mcp").with("server", server).with("act", act)
    }

    /// A server, and its tools while it is open.
    fn server(&self, server: &J, lines: &mut Vec<Line>) {
        let Some(name) = server.str("name") else { return };
        let state = server.str("state");
        let listed = server.flag("list");
        let tools = server.arr("tools");
        let open = self.open.contains(name);
        let why = server.str("why").unwrap_or_default();
        let can = |what: &str| server.arr("can").iter().any(|c| c.as_str() == Some(what));
        let mut buttons = vec![];
        if state == Some("signin") && can("signin") {
            buttons.push(button("Sign In", format!("signin:{name}")));
        }
        if can("toggle") {
            buttons.push(if state == Some("off") { button("Turn On", format!("on:{name}")) } else { button("Turn Off", format!("off:{name}")) });
        }
        if can("reconnect") && state != Some("off") {
            buttons.push(button(if self.agent == "codex" { "Read Again" } else { "Reconnect" }, format!("reconnect:{name}")));
        }
        // What is wrong with it is mended there.
        if listed && (open || !why.is_empty()) {
            buttons.push(button("Edit…", format!("edit:{name}")));
        }
        let place = if listed { "Your list" } else { place(server.str("where").unwrap_or_default()) };
        let when = when(server);
        let (note, dot, under) = match state {
            Some(state) => {
                let (words, tone) = said(state);
                let version = server.str("version").map(|v| format!("version {v}")).unwrap_or_default();
                let more = if when.is_empty() { version.as_str() } else { when };
                (words, Some(tone), if why.is_empty() { joined(place, more) } else { why.to_owned() })
            }
            // Beside those that have one it is as quiet as one that is off.
            None => (when, self.tells.is_none().then_some(Tone::Quiet), if why.is_empty() { place.to_owned() } else { why.to_owned() }),
        };
        let value = match tools.len() {
            0 => String::new(),
            1 => "1 tool".into(),
            n => format!("{n} tools"),
        };
        let press = (listed || !tools.is_empty()).then(|| format!("tools:{name}"));
        lines.push(Line::Row(Row { icon: Some(Icon::Server), dot, title: name.to_owned(), note: note.to_owned(), under, value, buttons, press, ..Row::default() }));
        for tool in tools.iter().take(200).filter(|_| open) {
            let Some(tool_name) = tool.str("name") else { continue };
            lines.push(Line::Row(Row { title: tool_name.to_owned(), code: true, note: tool.str("about").unwrap_or_default().lines().next().unwrap_or_default().to_owned(), inner: true, ..Row::default() }));
        }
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

/// When the chat has a server of the list as it is there now, or when it goes
/// from the chat; empty where the chat has it so.
fn when(server: &J) -> &'static str {
    match (server.str("from"), server.str("until")) {
        (Some("start"), _) => "Once Moonship starts it again",
        (Some("chat"), _) => "In a new chat",
        (Some(_), _) => "From your next message",
        (_, Some("start")) => "Until it is started again",
        (_, Some("chat")) => "For as long as this chat goes on",
        (_, Some(_)) => "Until your next message",
        _ => "",
    }
}

fn joined(one: &str, other: &str) -> String {
    [one, other].into_iter().filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// A count of servers, by itself.
fn servers(count: usize) -> String {
    if count == 1 { "1 server".into() } else { format!("{count} servers") }
}

impl Kind for Mcp {
    fn title(&self) -> String {
        "MCP Servers".into()
    }

    /// How many of its servers are connected, beside its name; how many there
    /// are where it does not tell that.
    fn said(&self) -> Option<String> {
        let all = self.servers.as_deref().filter(|s| !s.is_empty())?;
        if self.tells.is_some() {
            return Some(servers(all.len()));
        }
        let on = all.iter().filter(|s| s.str("state") == Some("on")).count();
        Some(format!("{on} of {} connected", all.len()))
    }

    fn look(&self) -> Option<J> {
        Some(look("mcp"))
    }

    fn told(&self) -> bool {
        self.servers.is_some()
    }

    fn took(&mut self, answer: &J) {
        if answer.get("servers").is_none() {
            return;
        }
        self.servers = Some(answer.arr("servers").to_vec());
        self.soon = answer.arr("soon").to_vec();
        self.tells = answer.str("tells").map(str::to_owned);
        let name = &self.name;
        let mut notes = vec![];
        if let Some(problem) = answer.str("problem") {
            notes.push((problem.to_owned(), Tone::Warn));
        }
        if let Some(why) = answer.str("none") {
            notes.push((format!("{name} has none of your list. {}.", why.trim_end_matches('.')), Tone::Quiet));
        }
        if answer.flag("commands") {
            notes.push((format!("{name} takes only servers that are a command."), Tone::Quiet));
        }
        match self.tells.as_deref() {
            None => {}
            Some(_) if answer.arr("servers").is_empty() => {}
            Some("") => notes.push((format!("{name} does not tell a chat whether they are connected."), Tone::Quiet)),
            Some(word) => notes.push((format!("{name} tells its state in its own {word}, in its Terminal."), Tone::Quiet)),
        }
        self.notes = notes;
    }

    fn lines(&self) -> Vec<Line> {
        let mut lines = vec![];
        if let Some(Signing { server, url, finish }) = &self.signing {
            let mut buttons = vec![];
            if url.is_some() {
                buttons.push(button("Open Sign-in Page", "page"));
            }
            buttons.push(button("Done", "signed"));
            let say = if url.is_some() { format!("Open {server}'s sign-in page, sign in there, then press Done.") } else { format!("Sign in to {server} in your browser, then press Done.") };
            lines.push(Line::Say(say, Tone::Plain, buttons));
            if *finish {
                lines.push(Line::Say("If the browser ends on a page that does not open, paste its address here:".into(), Tone::Plain, vec![]));
                lines.push(Line::Field("The address the browser ended on".into(), "Finish".into()));
            }
        }
        let all = self.servers.as_deref().unwrap_or_default();
        if all.is_empty() && self.soon.is_empty() {
            lines.push(Line::Say("No MCP servers are set up for this conversation.".into(), Tone::Plain, vec![]));
        }
        for server in all.iter().chain(&self.soon) {
            self.server(server, &mut lines);
        }
        lines.extend(self.notes.iter().map(|(words, tone)| Line::Say(words.clone(), *tone, vec![])));
        lines.push(Line::Say(String::new(), Tone::Plain, vec![button("Add a Server…", "add")]));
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
                self.signing = Some(Signing { server: server.to_owned(), url: None, finish: false });
                vec![Do::Ask(Self::ask(server, "signin"))]
            }
            "page" => match self.signing.as_ref().and_then(|signing| signing.url.clone()) {
                Some(url) => vec![Do::Then(Box::new(move |talk| talk.wants.push(Want::SignIn(talk.terminal, url))))],
                None => vec![],
            },
            "edit" => {
                let server = server.to_owned();
                vec![Do::Then(Box::new(move |talk| talk.wants.push(Want::Servers(Some(server)))))]
            }
            "add" => vec![Do::Then(Box::new(|talk| talk.wants.push(Want::Servers(None))))],
            "signed" => {
                self.signing = None;
                vec![Do::Ask(look("mcp"))]
            }
            "field" => match &self.signing {
                Some(signing) if !typed.is_empty() => vec![Do::Ask(Self::ask(&signing.server, "finish").with("address", typed))],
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
                let finish = answer.flag("waits") && (answer.flag("finish") || self.agent == "claude");
                self.signing = Some(Signing { server, url, finish });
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
    use super::super::super::panel::Panel;
    use super::super::sheet::Sheet;
    use super::*;

    /// What the panel of `agent` reads once it was answered so: its lines with
    /// their buttons.
    fn reads(agent: &str, name: &str, open: &[&str], answer: &str) -> Vec<String> {
        let mut mcp = Mcp::new(agent, name);
        mcp.open = open.iter().map(|server| (*server).to_owned()).collect();
        let mut sheet = Sheet::new("mcp", name, Box::new(mcp), false);
        sheet.heard(&look("mcp"), &J::parse(answer).unwrap());
        let mut said = String::new();
        sheet.describe(Default::default(), &mut said);
        said.lines().filter_map(|line| line.strip_prefix("parity-line ")?.split_once(' ').map(|(_, words)| words.to_owned())).collect()
    }

    #[test]
    fn a_server_of_the_list_says_so_and_leads_to_it_there() {
        let told = r#"{"servers":[
            {"name":"github","state":"on","where":"dynamic","list":true,"version":"0.6.2","tools":[{"name":"get_issue","about":"Reads an issue"}],"can":["toggle","reconnect","signin"]},
            {"name":"linear","state":"signin","where":"dynamic","list":true,"tools":[],"can":["toggle","reconnect","signin"]},
            {"name":"jira","state":"on","where":"user","tools":[],"can":["toggle","reconnect","signin"]},
            {"name":"search","state":"failed","why":"It ended at once.","where":"dynamic","list":true,"tools":[],"can":["toggle","reconnect","signin"]},
            {"name":"notion","state":"on","where":"dynamic","list":true,"until":"message","tools":[],"can":["toggle","reconnect","signin"]},
            {"name":"moonship","state":"on","where":"dynamic","tools":[],"can":["toggle","reconnect","signin"]}],
            "soon":[{"name":"docs","where":"dynamic","list":true,"from":"message","tools":[{"name":"find"}]},{"name":"slow","where":"dynamic","list":true,"why":"No answer within a minute."}]}"#;
        assert_eq!(
            reads("claude", "Claude Code", &["github"], told),
            [
                "github | Connected | Your list · version 0.6.2 | 1 tool [Turn Off] [Reconnect] [Edit…]",
                "get_issue | Reads an issue",
                "linear | Needs you to sign in | Your list [Sign In] [Turn Off] [Reconnect]",
                "jira | Connected | Yours [Turn Off] [Reconnect]",
                "search | Failed | It ended at once. [Turn Off] [Reconnect] [Edit…]",
                "notion | Connected | Your list · Until your next message [Turn Off] [Reconnect]",
                "moonship | Connected | Given at start [Turn Off] [Reconnect]",
                "docs | From your next message | Your list | 1 tool",
                "slow | No answer within a minute. [Edit…]",
                " [Add a Server…]",
            ]
        );
        // An earlier Moonship on the chat's computer says nothing of a list.
        assert_eq!(reads("codex", "Codex", &[], r#"{"servers":[{"name":"docs","state":"ready","tools":[],"can":["reconnect"]}]}"#), ["docs | Starts when it is used [Read Again]", " [Add a Server…]"]);
        assert_eq!(reads("claude", "Claude Code", &[], r#"{"servers":[],"soon":[]}"#), ["No MCP servers are set up for this conversation.", " [Add a Server…]"]);
    }

    #[test]
    fn an_agent_that_tells_no_state_is_shown_with_its_servers_and_where_to_look() {
        let told = |tells: &str, more: &str| format!(r#"{{"servers":[{{"name":"github","where":"dynamic","list":true,"tools":[{{"name":"get_issue"}},{{"name":"get_file"}}]}},{{"name":"postgres","where":"dynamic","list":true,"from":"start"}},{{"name":"wiki","where":"user"}}],"tells":"{tells}"{more}}}"#);
        assert_eq!(
            reads("pi", "Pi", &["github"], &told("/mcp", "")),
            [
                "github | Your list | 2 tools [Edit…]",
                "get_issue",
                "get_file",
                "postgres | Once Moonship starts it again | Your list",
                "wiki | Yours",
                "Pi tells its state in its own /mcp, in its Terminal.",
                " [Add a Server…]",
            ]
        );
        assert_eq!(
            reads("gemini", "Gemini CLI", &[], &told("", r#","commands":true"#))[3..],
            ["Gemini CLI takes only servers that are a command.", "Gemini CLI does not tell a chat whether they are connected.", " [Add a Server…]"]
        );
        assert_eq!(
            reads("qwen", "Qwen Code", &[], r#"{"servers":[],"tells":"","none":"Its arguments turn servers off"}"#),
            ["No MCP servers are set up for this conversation.", "Qwen Code has none of your list. Its arguments turn servers off.", " [Add a Server…]"]
        );
        // How many there are stands beside the name, where nothing says how
        // many are connected.
        let counts = |answer: &str| {
            let mut mcp = Mcp::new("pi", "Pi");
            mcp.took(&J::parse(answer).unwrap());
            mcp.said()
        };
        assert_eq!(counts(&told("/mcp", "")).as_deref(), Some("3 servers"));
        assert_eq!(counts(r#"{"servers":[{"name":"github"}],"tells":""}"#).as_deref(), Some("1 server"));
        assert_eq!(counts(r#"{"servers":[],"tells":""}"#), None);
    }

    /// Codex takes the address only since its Moonship says so; Claude Code
    /// always did.
    #[test]
    fn the_address_of_a_sign_in_is_asked_for_where_the_agent_takes_it() {
        let field = |agent: &str, answer: &str| {
            let mut mcp = Mcp::new(agent, agent);
            let request = mcp.act("signin:linear", "").into_iter().find_map(|asked| if let Do::Ask(request) = asked { Some(request) } else { None }).unwrap();
            mcp.done(&request, &J::parse(answer).unwrap());
            mcp.lines().iter().any(|line| matches!(line, Line::Field(..)))
        };
        assert!(field("claude", r#"{"url":"https://a.example/","waits":true}"#));
        assert!(!field("codex", r#"{"url":"https://a.example/","waits":true}"#));
        assert!(field("codex", r#"{"url":"https://a.example/","waits":true,"finish":true}"#));
        assert!(!field("claude", r#"{"waits":false,"finish":true}"#));
    }

    #[test]
    fn a_sign_in_that_does_not_begin_sends_nobody_to_the_browser() {
        let mut mcp = Mcp::new("claude", "Claude Code");
        let says = |mcp: &Mcp| mcp.lines().iter().any(|line| matches!(line, Line::Say(words, ..) if words.contains("in your browser")));
        let asked = mcp.act("signin:linear", "");
        assert!(says(&mcp));
        let [Do::Ask(request)] = &asked[..] else { panic!() };
        mcp.refused(request);
        assert!(!says(&mcp));
    }
}
