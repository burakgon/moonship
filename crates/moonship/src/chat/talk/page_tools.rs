//! What a page that a server brought for its tool (`visuals::apps`) asks of
//! that server (0.53): it calls a tool of it, and of no other. It may what
//! the agent may: where that does everything unasked the call goes at once,
//! else the person is asked on a card like any other, once, or for this chat.
//! The call stands under the page as a step, with what it gave.
//!
//! The server is not asked through the agent, whose program has no way for
//! that, but as Moonship tried it (`mcp_list::client::pages`).

use super::{J, Talk, js};
use crate::chat::visuals::apps;
use crate::mcp_list::client::pages;
use std::collections::HashSet;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// How long a card stands, and how many may wait at once, so that a page
/// cannot bury a person.
const STANDS: f64 = 10. * 60. * 1000.;
const MOST: usize = 4;
/// How long after a no the same is not asked again.
const NO: Duration = Duration::from_secs(30);
/// The most a page gives a tool, and gets of one.
const GIVES: usize = 64 << 10;
const GETS: usize = 384 << 10;
/// How much of it stands in the step.
const SHOWN: usize = 16 << 10;
const LOOKS: Duration = Duration::from_millis(40);

const REFUSED: &str = "The person did not allow this.";
const OVER: &str = "Nobody answered whether this is allowed.";
const TOO_MUCH: &str = "This is more than a page can give a tool.";

#[derive(Debug, Default)]
pub(super) struct PageTools {
    open: Vec<Card>,
    /// What the person allowed for all of this chat: server and tool.
    allowed: HashSet<(String, String)>,
    refused: Vec<(Call, Instant)>,
    going: Vec<Going>,
    /// The steps of the calls so far.
    steps: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Call {
    /// The item that shows the page.
    page: String,
    server: String,
    tool: String,
    given: J,
}

#[derive(Debug)]
struct Card {
    id: String,
    call: Call,
    until: f64,
    /// The requests that wait for it, by their keys.
    waits: Vec<String>,
}

#[derive(Debug)]
struct Going {
    step: J,
    waits: Vec<String>,
    heard: Receiver<Result<J, String>>,
}

/// Whether the agent of a chat in `state` does everything unasked as it is
/// now, also what reaches the web. While it plans it does not, whatever it
/// goes back to.
pub fn is_full(state: &J) -> bool {
    let mode = state.arr("options").iter().find(|option| option.str("id") == Some("mode"));
    let holds = |mode: &J| {
        let value = mode.str("value")?;
        mode.arr("choices").iter().find(|choice| choice.str("id") == Some(value)).and_then(|choice| choice.str("access")).map(|access| access == "full")
    };
    mode.and_then(holds).unwrap_or(false)
}

/// The words of a result, for its step.
fn words(result: &J) -> String {
    let said: Vec<&str> = result.arr("content").iter().filter_map(|part| part.str("text")).collect();
    let all = if said.is_empty() { result.get("structuredContent").map(J::pretty).unwrap_or_default() } else { said.join("\n") };
    let end = (0..=SHOWN.min(all.len())).rev().find(|at| all.is_char_boundary(*at)).unwrap_or_default();
    all[..end].to_owned()
}

impl Talk {
    /// A page asks for a tool of its server, by the request `key`: answered
    /// later with what that gave, or now with why it is not called.
    pub(super) fn page_tool(&mut self, key: &str, request: &J) -> Option<Result<J, String>> {
        let tools = &self.page_tools;
        if tools.open.iter().any(|card| card.waits.iter().any(|waits| waits == key)) || tools.going.iter().any(|going| going.waits.iter().any(|waits| waits == key)) {
            return None;
        }
        let id = request.str("id").unwrap_or_default();
        let app = self.item(id).and_then(|item| item.get("app").cloned());
        let Some((app, server)) = app.as_ref().and_then(|app| Some((app, app.str("server")?))) else { return Some(Err("This page is of no MCP server.".into())) };
        let tool = request.str("tool").filter(|tool| (1..=128).contains(&tool.len()) && tool.bytes().all(|b| b.is_ascii_graphic()));
        let Some(tool) = tool else { return Some(Err("The page named no tool.".into())) };
        let given = request.get("given").filter(|given| matches!(given, J::Obj(_))).cloned().unwrap_or_else(J::obj);
        if given.text().len() > GIVES {
            return Some(Err(TOO_MUCH.into()));
        }
        let call = Call { page: id.to_owned(), server: server.to_owned(), tool: tool.to_owned(), given };
        self.page_tools.refused.retain(|(_, at)| at.elapsed() < NO);
        if self.page_tools.refused.iter().any(|(no, _)| no.page == call.page && no.tool == call.tool) {
            return Some(Err(REFUSED.into()));
        }
        if is_full(&self.told) || self.page_tools.allowed.contains(&(call.server.clone(), call.tool.clone())) {
            self.page_calls(call, vec![key.to_owned()]);
            return None;
        }
        // The same of a page that was opened anew meanwhile is the same card.
        if let Some(card) = self.page_tools.open.iter_mut().find(|card| card.call == call) {
            card.waits.push(key.to_owned());
            return None;
        }
        if self.page_tools.open.len() >= MOST {
            return Some(Err("Other questions of this chat’s pages wait for the person already.".into()));
        }
        let choice = |id: &str, name: &str, how: &str| J::obj().with("id", id).with("name", name).with(how, true);
        let whose = app.str("tool").filter(|of| *of != tool).map_or_else(|| "The page asks for it, not the agent.".to_owned(), |of| format!("The page that {of} showed asks for it, not the agent."));
        let ask = self.new_id();
        let item = J::obj()
            .with("id", ask.as_str())
            .with("kind", "ask")
            .with("of", "allow")
            .with("state", "open")
            .with("title", format!("Allow {server} › {tool}?"))
            .with("code", call.given.pretty())
            .with("why", whose)
            .with("choices", J::Arr(vec![choice("allow", "Allow", "main"), choice("always", "Allow in This Chat", "standing"), choice("deny", "Don’t Allow", "no")]));
        self.page_tools.open.push(Card { id: ask, call, until: js::now_ms() + STANDS, waits: vec![key.to_owned()] });
        self.put(item);
        None
    }

    /// Whether the card `id` is one of these: then `choice` is what the
    /// person said.
    pub(super) fn page_answered(&mut self, id: &str, choice: Option<&str>) -> bool {
        let Some(at) = self.page_tools.open.iter().position(|card| card.id == id) else { return false };
        let Card { call, waits, .. } = self.page_tools.open.remove(at);
        match choice {
            Some("allow" | "always") => {
                if choice == Some("always") {
                    self.page_tools.allowed.insert((call.server.clone(), call.tool.clone()));
                }
                self.page_calls(call, waits);
            }
            _ => {
                self.page_tools.refused.push((call, Instant::now()));
                self.tell_pages(waits, Err(REFUSED.into()));
            }
        }
        true
    }

    fn page_calls(&mut self, call: Call, waits: Vec<String>) {
        let heard = pages::call(&call.server, &call.tool, call.given.clone());
        self.page_goes(call, waits, heard);
    }

    /// The step of a call that goes: under the page, after those before it.
    fn page_goes(&mut self, call: Call, waits: Vec<String>, heard: Receiver<Result<J, String>>) {
        let id = self.new_id();
        let mut step = J::obj().with("id", id.as_str()).with("kind", "step").with("verb", "tool").with("title", "Calling").with("what", format!("{} · {}", call.server, call.tool)).with("state", "doing").with("began", js::now_ms());
        if let Some(turn) = self.item(&call.page).and_then(|page| page.get("turn").cloned()) {
            step.set("turn", turn);
        }
        let at = self.under(&call.page).unwrap_or_else(|| self.new_at());
        self.page_tools.steps.insert(id);
        let step = step.with("at", at);
        self.put(step.clone());
        self.page_tools.going.push(Going { step, waits, heard });
    }

    /// The place under item `id` and the calls of its page that stand there;
    /// none where nothing follows those.
    pub(super) fn under(&self, id: &str) -> Option<f64> {
        let mut last = *self.ids.get(id)?;
        while self.entries.get(last + 1).is_some_and(|entry| self.page_tools.steps.contains(&entry.id)) {
            last += 1;
        }
        let (at, next) = (self.entries[last].at, self.entries.get(last + 1)?.at);
        Some(at + (next - at) / 2.).filter(|place| at < *place && *place < next)
    }

    fn tell_pages(&mut self, waits: Vec<String>, told: Result<J, String>) {
        for key in waits {
            self.later.tell_once(&key, told.clone().map_err(Into::into));
        }
    }

    /// The pages whose requests had these keys are gone, with whoever drew
    /// them: a card nobody waits for any more is withdrawn.
    pub(super) fn pages_left(&mut self, keys: &[String]) {
        for card in &mut self.page_tools.open {
            card.waits.retain(|waits| !keys.contains(waits));
        }
    }

    /// Hears of the calls that go, and closes the cards that are over.
    pub(super) fn pages_due(&mut self) {
        for mut going in std::mem::take(&mut self.page_tools.going) {
            let came = match going.heard.try_recv() {
                Ok(came) => came,
                Err(TryRecvError::Empty) => {
                    self.page_tools.going.push(going);
                    continue;
                }
                Err(TryRecvError::Disconnected) => Err("The MCP server did not answer.".into()),
            };
            let came = came.and_then(|result| apps::given_back(&result).filter(|result| result.text().len() <= GETS).ok_or_else(|| "The server gave what a page cannot take.".to_owned()));
            let (failed, out) = match &came {
                Ok(result) => (result.flag("isError"), words(result)),
                Err(why) => (true, why.clone()),
            };
            for (what, is) in [("title", J::from("Called")), ("state", J::from(if failed { "failed" } else { "done" })), ("out", J::from(out)), ("ms", J::from((js::now_ms() - going.step.num("began").unwrap_or_default()).max(0.)))] {
                going.step.set(what, is);
            }
            self.put(going.step);
            self.tell_pages(going.waits, came.map(|result| J::obj().with("result", result)));
        }
        let now = js::now_ms();
        let over: Vec<Card> = self.page_tools.open.extract_if(.., |card| card.waits.is_empty() || now >= card.until).collect();
        self.pages_withdrawn(over);
    }

    fn pages_withdrawn(&mut self, over: Vec<Card>) {
        for card in over {
            if let Some(item) = self.item(&card.id).filter(|item| item.str("state") == Some("open")) {
                self.put(item.with("state", "gone"));
            }
            self.tell_pages(card.waits, Err(OVER.into()));
        }
    }

    /// Another conversation begins in its place: nothing that was asked or
    /// allowed for this one's pages holds in it.
    pub(super) fn pages_end(&mut self) {
        let tools = std::mem::take(&mut self.page_tools);
        self.pages_withdrawn(tools.open);
        for going in tools.going {
            self.put(going.step.with("state", "failed").with("title", "Called"));
            self.tell_pages(going.waits, Err("Another conversation began.".into()));
        }
    }

    pub(super) fn pages_wake(&self) -> Option<Instant> {
        if !self.page_tools.going.is_empty() {
            return Some(Instant::now() + LOOKS);
        }
        let until = self.page_tools.open.iter().map(|card| card.until).fold(f64::INFINITY, f64::min);
        until.is_finite().then(|| Instant::now() + Duration::from_millis((until - js::now_ms()).clamp(0., STANDS) as u64 + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;
    use crate::chat::drive::Event;
    use std::sync::mpsc::{Sender, channel};

    fn shown(name: &str) -> (Tried, Taker) {
        let (mut t, mut d) = (talk(&format!("page-tools-{name}")), Taker::default());
        for item in [
            r#"{"id":"s","kind":"step","verb":"tool","title":"Called","what":"orbit · map","state":"done","turn":"t1"}"#,
            r#"{"id":"s-app","kind":"text","text":"::moonship-visual{file=\"a.html\" title=\"orbit · map\"}","turn":"t1","app":{"server":"orbit","tool":"map"}}"#,
            r#"{"id":"b","kind":"text","text":"Two places.","turn":"t1"}"#,
        ] {
            t.apply(Event::Set(request(item)), &mut d);
        }
        (t, d)
    }

    fn asks(t: &mut Tried, d: &mut Taker, key: &str, tool: &str) -> String {
        t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"page-tool","id":"s-app","tool":"{tool}","given":{{"at":1}}}}"#)), d)
    }

    /// Has the calls that go answered by the test.
    fn held(t: &mut Tried) -> Sender<Result<J, String>> {
        let (tell, heard) = channel();
        t.page_tools.going.last_mut().unwrap().heard = heard;
        tell
    }

    #[test]
    fn a_page_calls_a_tool_once_the_person_allowed_it_and_the_step_stands_under_it() {
        let (mut t, mut d) = shown("asks");
        assert_eq!(asks(&mut t, &mut d, "k1", "add"), "");
        // Opened anew, it asks the same: that is one card.
        assert_eq!((asks(&mut t, &mut d, "k2", "add"), t.asks().len()), (String::new(), 1));
        let ask = t.asks().remove(0);
        let card = t.item(&ask).unwrap();
        assert_eq!((card.str("title"), card.str("why")), (Some("Allow orbit › add?"), Some("The page that map showed asks for it, not the agent.")));
        assert_eq!(t.request(&person(), &request(&format!(r#"{{"key":"a1","do":"answer","ask":"{ask}","choice":"always"}}"#)), &mut d), r#"{"re":"a1","ok":true}"#);
        held(&mut t).send(Ok(request(r#"{"content":[{"type":"text","text":"Three."},{"type":"moon"}],"structuredContent":{"n":3},"more":1}"#))).unwrap();
        t.tick(Instant::now());
        let result = r#""ok":true,"result":{"content":[{"type":"text","text":"Three."}],"structuredContent":{"n":3}}}"#;
        assert_eq!(t.take_later(), ["k1", "k2"].map(|key| (key.to_owned(), format!(r#"{{"re":"{key}",{result}"#))));
        let items = t.recent(9);
        let at = items.iter().position(|item| item.str("what") == Some("orbit · add")).unwrap();
        assert_eq!((items[at - 1].str("id"), items[at + 1].str("id")), (Some("s-app"), Some("b")));
        assert_eq!((items[at].str("state"), items[at].str("out"), items[at].str("turn")), (Some("done"), Some("Three."), Some("t1")));
        // Allowed in this chat: the next one goes at once, and stands under it.
        assert_eq!((asks(&mut t, &mut d, "k3", "add"), t.asks().len()), (String::new(), 0));
        held(&mut t).send(Err("orbit: It ended.".into())).unwrap();
        t.tick(Instant::now());
        assert_eq!(t.take_later(), [("k3".to_owned(), r#"{"re":"k3","error":"orbit: It ended."}"#.to_owned())]);
        assert_eq!(t.recent(9)[at + 1].str("state"), Some("failed"));
    }

    #[test]
    fn the_page_told_after_the_answer_stands_under_its_step_and_both_stay() {
        let (mut t, _) = shown("stays");
        let (page, step) = (t.item("s-app").unwrap(), t.under("s").unwrap());
        t.remove(&["s-app".to_owned()]);
        t.put(page.with("at", step));
        t.put(request(r#"{"id":"t1","kind":"turn","at":0,"end":"done"}"#));
        let turn = t.counted(t.item("t1").unwrap());
        assert_eq!(turn.arr("keeps"), [J::from("s-app"), J::from("b")]);
    }

    #[test]
    fn a_no_holds_for_a_moment_and_no_page_but_a_servers_calls_anything() {
        let (mut t, mut d) = shown("no");
        assert_eq!(asks(&mut t, &mut d, "k1", "drop"), "");
        let ask = t.asks().remove(0);
        t.request(&person(), &request(&format!(r#"{{"key":"a1","do":"answer","ask":"{ask}","choice":"deny"}}"#)), &mut d);
        assert_eq!(t.take_later(), [("k1".to_owned(), format!(r#"{{"re":"k1","error":"{REFUSED}"}}"#))]);
        assert_eq!((asks(&mut t, &mut d, "k2", "drop"), t.asks().len()), (format!(r#"{{"re":"k2","error":"{REFUSED}"}}"#), 0));
        let other = t.request(&person(), &request(r#"{"key":"k3","do":"page-tool","id":"b","tool":"add"}"#), &mut d);
        assert_eq!(other, r#"{"re":"k3","error":"This page is of no MCP server."}"#);
        // Whoever drew the page is gone, and so is the question.
        assert_eq!((asks(&mut t, &mut d, "k4", "add"), t.asks().len()), (String::new(), 1));
        t.pages_left(&["k4".to_owned()]);
        t.tick(Instant::now());
        assert_eq!((t.asks().len(), t.take_later().len()), (0, 0));
    }

    #[test]
    fn with_full_access_a_page_is_not_asked_about() {
        let (mut t, mut d) = shown("full");
        t.told.set("options", request(r#"[{"id":"mode","value":"b","choices":[{"id":"b","access":"full"}]}]"#));
        assert_eq!((asks(&mut t, &mut d, "k1", "add"), t.asks().len(), t.page_tools.going.len()), (String::new(), 0, 1));
        // Another conversation in its place hears nothing of it any more.
        let tell = held(&mut t);
        t.pages_end();
        assert!(tell.send(Ok(J::obj())).is_err() && t.take_later().len() == 1);
    }
}
