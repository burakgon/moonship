//! The MCP servers of a Claude Code that goes on in its Terminal (0.53): how
//! each stands, as Moonship's mod hears it, and what one of them asks of the
//! person.
//!
//! What a server asks, a mod is not told. Claude Code has a hook for it that
//! may answer in the person's place, and asks in the Terminal itself where
//! that says nothing. Moonship's ([`run`], `moonship hook claude-asks`) goes
//! to the program that holds the mod's line ([`super::line`]), which gives
//! what is asked to the reader of the conversation, and the answer back. That
//! is a person's, given on the card of the chat. Where nobody has the chat
//! open, and from the moment on that the last one leaves it, the Terminal
//! asks.
use super::line::{Lines, below, folder, sockets};
use super::*;
use crate::chat::{form, host};
use crate::sys;
use std::io::Write;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;

/// The most a server's question may be.
const MOST: u64 = 1 << 20;
/// How long Claude Code may take over a change to a server.
const CHANGES: Duration = Duration::from_secs(20);
/// How long the panel waits, after a change, for one that connects.
const CONNECTS: Duration = Duration::from_secs(5);
/// And for word of how they stand, where the change makes no difference.
const SAME: Duration = Duration::from_secs(1);

/// Whether process `pid` is the hook.
pub(super) fn asks(pid: sys::Pid) -> bool {
    host::moonship(pid) && sys::arguments(pid).get(1..).is_some_and(|said| said == ["hook", "claude-asks"])
}

/// `moonship hook claude-asks`: what a server asks stands in its input. It
/// says the person's answer in Claude Code's own form, or nothing.
pub fn run() {
    let mut asked = String::new();
    if std::io::stdin().take(MOST).read_to_string(&mut asked).is_err() {
        return;
    }
    if let Some(answer) = J::parse_agent(&asked).and_then(|asked| answer(&asked)) {
        let mut said = J::obj().with("hookEventName", "Elicitation");
        for (name, value) in answer.members() {
            said.set(name, value.clone());
        }
        println!("{}", J::obj().with("hookSpecificOutput", said).text());
    }
}

fn answer(asked: &J) -> Option<J> {
    let me = std::process::id() as sys::Pid;
    let (_, path) = sockets(&folder()).find(|(pid, _)| sys::parent(*pid).is_some_and(|code| below(me, code)))?;
    let mut line = UnixStream::connect(path).ok()?;
    line.write_all(format!("{}\n", asked.text()).as_bytes()).ok()?;
    let mut said = String::new();
    line.read_to_string(&mut said).ok()?;
    J::parse(&said)
}

/// The hooks that wait at the program that holds the line.
#[derive(Default)]
pub(super) struct Forms {
    /// Whether somebody has the chat open.
    wanted: bool,
    waits: Vec<Waits>,
    count: u64,
}

struct Waits {
    id: String,
    stream: UnixStream,
    heard: Lines,
}

impl Forms {
    /// The hook of process `pid` came: where nobody looks it is let go at once.
    pub(super) fn comes(&mut self, pid: sys::Pid, stream: UnixStream) {
        if self.wanted {
            self.count += 1;
            self.waits.push(Waits { id: format!("{pid}-{}", self.count), stream, heard: Lines::default() });
        }
    }

    pub(super) fn fds(&self) -> impl Iterator<Item = RawFd> {
        self.waits.iter().map(|waits| waits.stream.as_raw_fd())
    }

    /// What the hooks at `ready` have to say, as lines for the reader: one
    /// that ended, as with a turn that was stopped, waits no more.
    pub(super) fn hear(&mut self, ready: impl Iterator<Item = RawFd>) -> Vec<String> {
        let mut said = Vec::new();
        for fd in ready {
            let Some(at) = self.waits.iter().position(|waits| waits.stream.as_raw_fd() == fd) else { continue };
            let waits = &mut self.waits[at];
            let about = J::obj().with("form", waits.id.as_str());
            match waits.heard.read(&mut waits.stream) {
                Some(lines) => said.extend(lines.iter().filter_map(|line| J::parse_agent(std::str::from_utf8(line).ok()?)).map(|request| about.clone().with("request", request))),
                None => {
                    self.waits.remove(at);
                    said.push(about);
                }
            }
        }
        said.iter().map(|said| format!("{}\n", said.text())).collect()
    }

    /// Whether `line` of the reader is about them, and for no mod.
    pub(super) fn takes(&mut self, line: &[u8]) -> bool {
        let Some(said) = std::str::from_utf8(line).ok().and_then(J::parse) else { return false };
        if let Some(wanted) = said.get("forms") {
            self.wanted = *wanted == J::Bool(true);
            if !self.wanted {
                self.waits.clear();
            }
            return true;
        }
        let Some(id) = said.str("form") else { return false };
        if let Some(at) = self.waits.iter().position(|waits| waits.id == id) {
            let mut waits = self.waits.remove(at);
            if let Some(reply) = said.get("reply") {
                let _ = waits.stream.write_all(format!("{}\n", reply.text()).as_bytes());
            }
        }
        true
    }

    /// Nobody answers them any more: the Terminal asks.
    pub(super) fn let_go(&mut self) {
        (self.wanted, self.waits) = (false, Vec::new());
    }
}

/// What the chat knows of them.
#[derive(Debug, Default)]
pub(super) struct Served {
    servers: Vec<J>,
    /// What was asked of the mod about one, by its number, for which key.
    asked: Vec<(u64, String)>,
    /// What was done is answered once none connects any more, or at that time.
    settles: Vec<(String, Instant)>,
    /// The cards of what is asked, by the ids the line has for them.
    open: Vec<(String, String)>,
    /// Whether the line was told that somebody looks.
    looks: Option<bool>,
    notes: u32,
}

impl Served {
    /// Whether one of them asks something.
    pub(super) fn asks(&self) -> bool {
        !self.open.is_empty()
    }
}

impl Follow {
    /// How they stand from now on. That one was lost in the midst of the
    /// conversation is said in it: what Claude can do is less then. One that
    /// did not start, or waits for a sign-in from the beginning, the panel has.
    pub(super) fn servers_are(&mut self, told: &J) {
        let known = J::obj().with("mcpServers", J::Arr(told.as_arr().iter().map(|server| server.clone().with("status", server.str("state").unwrap_or_default())).collect()));
        let mut servers = crate::chat::drive::claude::mcp_servers(&known);
        let mut now = match servers.remove("servers") {
            Some(J::Arr(now)) => now,
            _ => Vec::new(),
        };
        for server in &mut now {
            server.set("can", J::Arr(vec![J::from("toggle"), J::from("reconnect")]));
            if server.str("state") == Some("signin") {
                server.set("why", "Sign in to it with /mcp in the Terminal.");
            }
        }
        let was_on = |name: Option<&str>| self.servers.servers.iter().any(|server| server.str("name") == name && server.str("state") == Some("on"));
        let lost: Vec<String> = now
            .iter()
            .filter(|server| was_on(server.str("name")))
            .filter_map(|server| {
                let name = server.str("name")?;
                match server.str("state")? {
                    "signin" => Some(format!("The MCP server {name} wants you to sign in again: type /mcp in the Terminal.")),
                    "failed" => Some(format!("The MCP server {name} does not answer any more. Connect it again in MCP Servers.")),
                    _ => None,
                }
            })
            .collect();
        let connects = now.iter().any(|server| server.str("state") == Some("starting"));
        self.servers.servers = now;
        for (_, until) in &mut self.servers.settles {
            *until = if connects { Instant::now() + CONNECTS } else { Instant::now() };
        }
        for words in lost {
            self.servers.notes += 1;
            let id = format!("server-{}-{}", std::process::id(), self.servers.notes);
            self.says(&id, "warn", &words);
        }
    }

    fn servers_told(&self) -> J {
        J::obj().with("servers", J::Arr(self.servers.servers.clone()))
    }

    /// What the panel of the servers asks. Claude Code changes one between two
    /// turns alone.
    pub(super) fn asks_of_servers(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        if !self.line.can("mcp") {
            return Err(crate::chat::asked::NOT_HERE.into());
        }
        if what == "look" {
            return Ok(Some(self.servers_told()));
        }
        let server = request.str("server").filter(|name| self.servers.servers.iter().any(|server| server.str("name") == Some(name))).ok_or("Claude Code has no such server.")?;
        let does = match request.str("act") {
            Some("on") => "enable",
            Some("off") => "disable",
            Some("reconnect") => "reconnect",
            _ => return Err("Do it with /mcp in the Terminal.".into()),
        };
        if self.works() || self.told.status == "blocked" {
            return Err("Claude Code changes its servers once it is quiet.".into());
        }
        let asked = self.line.ask(J::obj().with("do", "mcp").with("args", format!("{does} {server}")), CHANGES).ok_or(crate::chat::asked::NOT_HERE)?;
        self.servers.asked.push((asked, key.to_owned()));
        Ok(None)
    }

    /// Whether what came of request `n` was asked for a panel: it has the
    /// servers as they stand after that.
    pub(super) fn server_did(&mut self, n: u64, said: &Result<J, String>) -> bool {
        let Some(at) = self.servers.asked.iter().position(|(asked, _)| *asked == n) else { return false };
        let key = self.servers.asked.remove(at).1;
        match said {
            Ok(_) => {
                let connects = self.servers.servers.iter().any(|server| server.str("state") == Some("starting"));
                self.servers.settles.push((key, Instant::now() + if connects { CONNECTS } else { SAME }));
            }
            Err(_) => self.events.push(Event::Answer(key, Err("Claude Code could not do that.".into()))),
        }
        true
    }

    pub(super) fn servers_wake(&self) -> Option<Instant> {
        self.servers.settles.iter().map(|(_, until)| *until).min()
    }

    /// The panel has the servers as they stand after what was done.
    pub(super) fn servers_settle(&mut self, now: Instant) {
        let (due, wait) = std::mem::take(&mut self.servers.settles).into_iter().partition(|(_, until)| *until <= now);
        self.servers.settles = wait;
        let due: Vec<(String, Instant)> = due;
        for (key, _) in due {
            self.events.push(Event::Answer(key, Ok(self.servers_told())));
        }
    }

    /// The line is gone: the Terminal asks what was asked, and has the servers.
    pub(super) fn none_served(&mut self) {
        self.servers_settle(Instant::now() + CONNECTS);
        for (_, key) in std::mem::take(&mut self.servers.asked) {
            self.events.push(Event::Answer(key, Err("Claude Code stopped before it answered.".into())));
        }
        self.servers.servers.clear();
        self.servers.looks = None;
        self.no_forms();
    }

    fn no_forms(&mut self) {
        let gone: Vec<String> = std::mem::take(&mut self.servers.open).into_iter().map(|(_, card)| card).collect();
        if !gone.is_empty() {
            self.events.push(Event::Gone(gone));
        }
    }

    /// What servers ask comes here while somebody looks, and to the Terminal
    /// from then on.
    pub(super) fn shows_forms(&mut self, looks: bool) {
        if self.servers.looks == Some(looks) || !self.line.tells(&J::obj().with("forms", looks)) {
            return;
        }
        self.servers.looks = Some(looks);
        if !looks {
            self.no_forms();
        }
    }

    /// A server asks `asked`; or what waited for the answer to `form` is gone.
    pub(super) fn is_to_fill(&mut self, form: &str, asked: Option<&J>) {
        let Some(asked) = asked else {
            if let Some(at) = self.servers.open.iter().position(|(open, _)| open == form) {
                self.events.push(Event::Gone(vec![self.servers.open.remove(at).1]));
            }
            return;
        };
        self.grow();
        let id = format!("form-{form}");
        // What a card cannot show the Terminal's own dialog does.
        let Some(mut card) = form::card(J::obj().with("id", id.as_str()), asked) else {
            self.line.tells(&J::obj().with("form", form));
            return;
        };
        if let Some(turn) = self.reader.turn() {
            card.set("turn", turn);
        }
        self.stands(&card);
        self.events.push(Event::Set(card));
        self.servers.open.push((form.to_owned(), id));
    }

    /// The person's `answer` to the card `id`, where that is one of these.
    pub(super) fn fills_a_form(&mut self, id: &str, answer: &J) -> Option<Result<bool, String>> {
        let at = self.servers.open.iter().position(|(_, card)| card == id)?;
        let (form, _) = self.servers.open.remove(at);
        let went = self.line.tells(&J::obj().with("form", form).with("reply", form::reply(answer)));
        self.tell_state();
        Some(if went { Ok(false) } else { Err("Claude Code did not take the answer.".into()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_waits_while_somebody_looks_and_has_the_persons_answer_or_none() {
        let mut forms = Forms::default();
        let pair = || UnixStream::pair().unwrap();
        // Nobody looks: it is let go, and the Terminal asks.
        let (mut hook, line) = pair();
        forms.comes(7, line);
        let mut said = String::new();
        hook.read_to_string(&mut said).unwrap();
        assert_eq!(said, "");
        // What it asks goes to the reader, and the answer back.
        assert!(forms.takes(b"{\"forms\":true}\n") && !forms.takes(b"{\"do\":\"context\",\"n\":1}\n"));
        let (mut hook, line) = pair();
        forms.comes(7, line);
        hook.write_all(b"{\"message\":\"Who?\"}\n").unwrap();
        let ready: Vec<RawFd> = forms.fds().collect();
        assert_eq!(forms.hear(ready.into_iter()), ["{\"form\":\"7-1\",\"request\":{\"message\":\"Who?\"}}\n"]);
        assert!(forms.takes(br#"{"form":"7-1","reply":{"action":"accept"}}"#) && forms.fds().count() == 0);
        hook.read_to_string(&mut said).unwrap();
        assert_eq!(said, "{\"action\":\"accept\"}\n");
        // One that is stopped, and one that waits as the last reader leaves.
        let (hook, line) = pair();
        forms.comes(8, line);
        drop(hook);
        let ready: Vec<RawFd> = forms.fds().collect();
        assert_eq!(forms.hear(ready.into_iter()), ["{\"form\":\"8-2\"}\n"]);
        let (mut hook, line) = pair();
        forms.comes(9, line);
        forms.takes(b"{\"forms\":false}\n");
        said.clear();
        hook.read_to_string(&mut said).unwrap();
        assert_eq!((said.as_str(), forms.fds().count()), ("", 0));
    }

    fn reader() -> Follow {
        let told = Told { pid: std::process::id() as i32, session: "one".into(), folder: "/w/orbit".into(), ..Told::default() };
        Follow::new(Watch::nobody(0), told)
    }

    fn items(reader: &mut Follow) -> Vec<J> {
        reader.events.drain(..).filter_map(|event| if let Event::Set(item) = event { Some(item) } else { None }).collect()
    }

    #[test]
    fn a_server_that_was_lost_is_said_once_and_one_that_never_came_is_the_panels() {
        let mut reader = reader();
        let mut told = |servers: &str| {
            reader.servers_are(&J::parse(servers).unwrap());
            items(&mut reader).iter().filter_map(|item| item.str("text").map(str::to_owned)).collect::<Vec<_>>()
        };
        assert!(told(r#"[{"name":"docs","state":"failed"},{"name":"mail","state":"needs-auth"},{"name":"wiki","state":"connected"},{"name":"old","state":"disabled"}]"#).is_empty());
        const LOST: &str = r#"[{"name":"docs","state":"failed"},{"name":"wiki","state":"failed"}]"#;
        assert_eq!(told(LOST), ["The MCP server wiki does not answer any more. Connect it again in MCP Servers."]);
        assert!(told(LOST).is_empty());
        assert_eq!(reader.servers_told().text(), r#"{"servers":[{"name":"docs","state":"failed","tools":[],"can":["toggle","reconnect"]},{"name":"wiki","state":"failed","tools":[],"can":["toggle","reconnect"]}]}"#);
    }

    #[test]
    fn what_was_done_is_answered_with_how_the_servers_stand_after_it() {
        let mut reader = reader();
        reader.servers.asked = vec![(3, "k1".into())];
        assert!(reader.server_did(3, &Ok(J::obj())) && !reader.server_did(3, &Ok(J::obj())));
        let mut told = |state: &str, later: Duration| {
            reader.servers_are(&J::parse(&format!(r#"[{{"name":"wiki","state":"{state}"}}]"#)).unwrap());
            reader.servers_settle(Instant::now() + later);
            reader.events.drain(..).filter_map(|event| if let Event::Answer(key, Ok(told)) = event { Some((key, told.arr("servers")[0].str("state").unwrap().to_owned())) } else { None }).collect::<Vec<_>>()
        };
        assert!(told("pending", SAME).is_empty());
        assert_eq!(told("connected", Duration::ZERO), [("k1".to_owned(), "on".to_owned())]);
        assert_eq!(reader.servers_wake(), None);
    }

    #[test]
    fn what_a_server_asks_is_a_card_that_goes_with_what_waited_for_it() {
        let mut reader = reader();
        let asked = J::parse(r#"{"mcp_server_name":"asker","message":"Who is it for?","mode":"form","requested_schema":{"type":"object","properties":{"name":{"type":"string"}}}}"#).unwrap();
        reader.is_to_fill("7-1", Some(&asked));
        let card = items(&mut reader).remove(0);
        assert_eq!((card.str("id"), card.str("of"), card.str("server")), (Some("form-7-1"), Some("form"), Some("asker")));
        assert!(reader.servers.asks());
        reader.is_to_fill("7-1", None);
        assert!(matches!(&reader.events[..], [Event::Gone(ids)] if ids == &["form-7-1"]) && !reader.servers.asks());
        // Its line is gone: said, and nothing is taken for answered.
        reader.is_to_fill("7-2", Some(&asked));
        assert!(reader.fills_a_form("form-7-2", &J::obj().with("choice", "decline")).unwrap().is_err() && reader.fills_a_form("form-7-2", &J::obj()).is_none());
    }
}
