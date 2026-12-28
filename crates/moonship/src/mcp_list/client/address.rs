//! A server at an address: each message a request over HTTP, each answer one
//! message, or a stream of them that may never end.

use super::{Around, HERE, MOST_READ, NEW, No, Over, REFUSED, SILENT, SSE, TOO_MUCH, WITH_AN_ERROR, Way, answers, error_of};
use crate::chat::js::J;
use crate::hearing::http::{Answer, Call, NoAnswer};
use crate::mcp_list::host;
use std::io::{BufRead, Read};
use std::time::{Duration, Instant};

/// How often an address may lead on to another before it is given up.
const MOST_LED: usize = 4;
/// How much of a refusal is read.
const REFUSAL: u64 = 64 << 10;

pub struct Address<'a> {
    url: String,
    /// What it is asked with, as an agent is told it.
    headers: &'a [(String, String)],
    around: &'a Around<'a>,
    /// The version of the protocol spoken; none before an older server's
    /// greeting is answered.
    version: String,
    /// What an older server knows this talk by.
    session: Option<String>,
    asked: u64,
}

impl<'a> Address<'a> {
    pub fn new(url: &str, headers: &'a [(String, String)], around: &'a Around<'a>) -> Address<'a> {
        Address { url: url.to_owned(), headers, around, version: String::new(), session: None, asked: 0 }
    }

    fn has(&self, name: &str) -> bool {
        self.headers.iter().any(|(known, _)| known.eq_ignore_ascii_case(name))
    }

    /// A request to the address, over by `until`, with the server's headers.
    fn call(&self, until: Instant) -> Call {
        let mut call = Call::to(&self.url);
        call.seconds = until.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u64;
        for (name, value) in self.headers {
            call = call.header(name, value);
        }
        if !self.has("User-Agent") {
            call = call.header("User-Agent", concat!("moonship/", env!("CARGO_PKG_VERSION")));
        }
        if !self.version.is_empty() {
            call = call.header("MCP-Protocol-Version", &self.version);
        }
        if let Some(session) = &self.session {
            call = call.header("MCP-Session-Id", session);
        }
        // By the way out that programs in a Terminal here take.
        let set = |names: &[&str]| names.iter().find_map(|name| (self.around.variable)(name)).filter(|value| !value.is_empty());
        let names: &[&str] = if self.url.to_ascii_lowercase().starts_with("https:") { &["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] } else { &["http_proxy", "all_proxy", "ALL_PROXY"] };
        match set(names) {
            Some(proxy) => call.through(&proxy, &set(&["no_proxy", "NO_PROXY"]).unwrap_or_default()),
            None => call,
        }
    }

    fn post(&self, method: &str, message: &J, until: Instant) -> Result<Answer, No> {
        if Instant::now() >= until {
            return Err(No::Late);
        }
        let mut call = self.call(until).header("Content-Type", "application/json").header("Accept", "application/json, text/event-stream");
        if self.version == NEW {
            call = call.header("Mcp-Method", method);
            // What is called or read by a name says that beside it, too.
            let name = message.get("params").and_then(|params| params.str(if method == "resources/read" { "uri" } else { "name" }));
            if let Some(name) = name.filter(|name| matches!(method, "tools/call" | "resources/read") && name.bytes().all(|b| b.is_ascii_graphic())) {
                call = call.header("Mcp-Name", name);
            }
        }
        call.text(&message.text()).begin().map_err(|none| self.unreached(none, until))
    }

    fn unreached(&self, none: NoAnswer, until: Instant) -> No {
        const TIME_WAS_UP: i32 = 28;
        if none.code == TIME_WAS_UP && Instant::now() + Duration::from_millis(100) >= until {
            return No::Late;
        }
        let why = if none.code == 0 { format!("curl, which asks an address, is not on {HERE}.") } else { format!("No connection to {}.", host(&self.url).unwrap_or(&self.url)) };
        No::Over(Over::with(why, &none.why))
    }

    /// The answer to the request just asked, out of what `answer` brings.
    fn message(&self, mut answer: Answer, until: Instant) -> Result<J, No> {
        let events = answer.header("Content-Type").is_some_and(|kind| kind.to_ascii_lowercase().starts_with("text/event-stream"));
        let mut body = (&mut answer.body).take(MOST_READ as u64);
        let mut some = Vec::new();
        if !events {
            let _ = body.read_to_end(&mut some);
            if let Some(result) = self.result(&some) {
                return result;
            }
        }
        // An event is lines up to an empty one, its words after `data:`.
        let (mut event, mut more) = (Vec::new(), events);
        while more {
            some.clear();
            more = matches!(body.read_until(b'\n', &mut some), Ok(1..));
            let line = some.trim_ascii_end();
            if let Some(words) = line.strip_prefix(b"data:") {
                event.extend_from_slice(words);
                event.push(b'\n');
            } else if line.is_empty() {
                if let Some(result) = self.result(&event) {
                    return result;
                }
                event.clear();
            }
        }
        Err(if body.limit() == 0 {
            No::Over(Over::failed(TOO_MUCH))
        } else if Instant::now() >= until {
            No::Late
        } else {
            No::Gone
        })
    }

    /// What `text` answers to the request just asked, if it does.
    fn result(&self, text: &[u8]) -> Option<Result<J, No>> {
        let message = match J::parse_agent(String::from_utf8_lossy(text).trim())? {
            J::Arr(messages) => messages.into_iter().find(|message| message.get("method").is_none() && answers(message, self.asked))?,
            message => Some(message).filter(|message| message.get("method").is_none() && answers(message, self.asked))?,
        };
        Some(error_of(&message).map_or_else(|| Ok(message.get("result").cloned().unwrap_or_default()), Err))
    }

    /// What it means that the address refused `method` with `answer`.
    fn refused(&self, method: &str, mut answer: Answer, until: Instant) -> No {
        let status = answer.status;
        let mut body = Vec::new();
        let _ = (&mut answer.body).take(REFUSAL).read_to_end(&mut body);
        // By their ending those are known that speak only SSE; the others by
        // the stream they open.
        let sse = self.url.split(['?', '#']).next().is_some_and(|place| place.trim_end_matches('/').ends_with("/sse"));
        if status == 401 || status == 403 && self.has("Authorization") {
            let challenge = answer.header("WWW-Authenticate").unwrap_or_default().to_ascii_lowercase();
            if self.has("Authorization") || !self.headers.is_empty() && !challenge.contains("resource_metadata") {
                return No::Over(Over::with(REFUSED, &words(&body)));
            }
            return No::Over(if sse { Over::failed(SSE) } else { Over::SignIn });
        }
        if let Some(error) = J::parse_agent(String::from_utf8_lossy(&body).trim()).filter(|message| message.get("error").is_some_and(|error| error.num("code").is_some())).and_then(|message| error_of(&message)) {
            return error;
        }
        if method == "initialize" && (400..500).contains(&status) && self.streams(until) {
            return No::Over(Over::failed(SSE));
        }
        No::Status(status)
    }

    /// Whether the address opens the stream of the older way, whose first
    /// event names another address to write to.
    fn streams(&self, until: Instant) -> bool {
        let until = until.min(Instant::now() + Duration::from_secs(5));
        let Ok(mut answer) = self.call(until).header("Accept", "text/event-stream").begin() else { return false };
        let mut lines = (&mut answer.body).take(REFUSAL).lines().map_while(Result::ok);
        answer.status == 200 && lines.find(|line| line.starts_with("event:")).is_some_and(|line| line[6..].trim() == "endpoint")
    }

    /// Goes where `answer` leads: to another place of the same host, or
    /// anywhere where nothing goes along that is for this one alone.
    fn lead(&mut self, answer: &Answer) -> Result<(), No> {
        let to = answer.header("Location").and_then(|to| beside(&self.url, to)).ok_or(No::Status(answer.status))?;
        let same = host(&to).zip(host(&self.url)).is_some_and(|(one, other)| one.eq_ignore_ascii_case(other));
        let less = self.url.to_ascii_lowercase().starts_with("https:") && !to.to_ascii_lowercase().starts_with("https:");
        // Only by these two an agent, too, asks there what it asked here.
        if !matches!(answer.status, 307 | 308) || less || !same && !self.headers.is_empty() {
            let place = to.split_once("://").map_or(to.as_str(), |(_, place)| place).split(['?', '#']).next().unwrap_or_default();
            return Err(No::Over(Over::failed(format!("The address leads elsewhere, to {}.", place.trim_end_matches('/')))));
        }
        self.url = to;
        Ok(())
    }
}

impl Way for Address<'_> {
    fn ask(&mut self, method: &str, params: J, until: Instant) -> Result<J, No> {
        self.asked += 1;
        let message = J::obj().with("jsonrpc", "2.0").with("id", self.asked).with("method", method).with("params", params);
        let mut status = 0;
        for _ in 0..MOST_LED {
            let answer = self.post(method, &message, until)?;
            status = answer.status;
            match status {
                200..=299 => {
                    if let Some(session) = answer.header("MCP-Session-Id") {
                        self.session = Some(session.to_owned());
                    }
                    return self.message(answer, until);
                }
                300..=399 => self.lead(&answer)?,
                _ => return Err(self.refused(method, answer, until)),
            }
        }
        Err(No::Status(status))
    }

    fn tell(&mut self, method: &str, until: Instant) {
        let _ = self.post(method, &J::obj().with("jsonrpc", "2.0").with("method", method), until.min(Instant::now() + Duration::from_secs(5)));
    }

    fn speaks(&mut self, version: &str) {
        version.clone_into(&mut self.version);
    }

    fn anew(&mut self) -> Result<bool, Over> {
        self.session = None;
        Ok(false)
    }

    fn end(&mut self) {
        if self.session.is_some() {
            let _ = self.call(Instant::now() + Duration::from_secs(2)).method("DELETE").begin();
        }
    }

    fn why(&self, no: No) -> Over {
        match no {
            No::Over(over) => over,
            No::Late => Over::failed(SILENT),
            No::Status(status) => Over::failed(format!("The address answers {status}.")),
            No::Error(_, words, _) => Over::with(WITH_AN_ERROR, &words),
            No::Gone => Over::failed("The address answers, but not as an MCP server."),
        }
    }
}

/// The words of a refusal: what its JSON says of it, the first of them. None
/// is cut in two, as it may be a key.
fn words(body: &[u8]) -> String {
    let message = J::parse_agent(String::from_utf8_lossy(body).trim()).unwrap_or_default();
    let error = message.get("error").and_then(|error| error.str("message").or_else(|| error.as_str()));
    let text = message.str("error_description").or_else(|| message.str("message")).or(error).unwrap_or_default();
    let first = crate::mcp_list::cut(text, 300);
    if first.len() == text.len() { text.to_owned() } else { first.rsplit_once(char::is_whitespace).map_or_else(String::new, |(whole, _)| format!("{whole} …")) }
}

/// The address `to`, as a page at `url` says one.
fn beside(url: &str, to: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let place = rest.split(['?', '#']).next()?;
    let to = match to {
        _ if to.contains("://") => to.to_owned(),
        _ if to.starts_with("//") => format!("{scheme}:{to}"),
        _ if to.starts_with('/') => format!("{scheme}://{}{to}", &rest[..end]),
        _ => format!("{scheme}://{}/{to}", place.rfind('/').map_or(place, |at| &place[..at])),
    };
    (host(&to).is_some() && !to.contains(char::is_whitespace)).then_some(to)
}

#[cfg(test)]
mod tests {
    use super::beside;

    #[test]
    fn an_address_leads_on_as_a_page_does() {
        for (url, to, wanted) in [
            ("https://a.example/mcp?x=1", "/mcp/", Some("https://a.example/mcp/")),
            ("https://a.example/v1/mcp", "sse?y", Some("https://a.example/v1/sse?y")),
            ("https://a.example", "mcp", Some("https://a.example/mcp")),
            ("https://a.example?x", "/mcp", Some("https://a.example/mcp")),
            ("http://a.example/mcp", "//b.example/mcp", Some("http://b.example/mcp")),
            ("http://a.example/mcp", "https://b.example:8443/mcp", Some("https://b.example:8443/mcp")),
            ("http://a.example/mcp", "file:///etc/hosts", None),
        ] {
            assert_eq!(beside(url, to).as_deref(), wanted, "{url} {to}");
        }
    }
}
