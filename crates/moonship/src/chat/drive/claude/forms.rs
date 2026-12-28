//! What an MCP server asks of the person in a chat with Claude Code (0.51),
//! as its program hands it on (`elicitation`, 2.1.358): a card of
//! `chat::form`. Claude Code looks at no answer itself. It takes a form with
//! another in it for none and says so to the server before anybody is asked,
//! and what still waits as a turn is stopped it takes back, with `cancel` to
//! the server.

use super::{Ask, Claude};
use crate::chat::drive::Event;
use crate::chat::form;
use crate::chat::js::J;

/// The request, and what the card's `Ask` has in place of a tool.
pub(super) const ASKS: &str = "elicitation";
/// How many pages are kept in mind whose end was not told: a server need not
/// tell it.
const PAGES: usize = 8;

/// A page a server asked to be opened.
#[derive(Debug)]
pub(super) struct Page {
    card: String,
    server: String,
    id: String,
    title: String,
    /// The person said that they opened it.
    opened: bool,
    /// The server said that all is done there, before that.
    over: bool,
}

impl Claude {
    pub(super) fn server_asks(&mut self, request: String, asked: &J) {
        let id = super::ask_id(&request);
        let Some(mut item) = form::card(J::obj().with("id", id.as_str()), asked) else {
            self.answers(&request, J::obj().with("action", "decline"), &J::Null);
            return self.note("warn", &form::declined(asked), None);
        };
        let server = asked.str("mcp_server_name").unwrap_or_default();
        if let Some(step) = self.step_of_server(server) {
            item.set("step", step);
        }
        if let Some(page) = asked.str("elicitation_id").filter(|_| item.str("of") == Some(form::LINK)) {
            self.pages.push(Page { card: id.clone(), server: server.to_owned(), id: page.to_owned(), title: item.str("title").unwrap_or_default().to_owned(), opened: false, over: false });
            let more = self.pages.len().saturating_sub(PAGES);
            self.pages.drain(..more);
        }
        self.asks.insert(id, Ask { request, tool: ASKS.to_owned(), input: asked.clone(), tool_use: J::Null, suggestions: Vec::new(), item: item.clone() });
        self.events.push(Event::Set(item));
    }

    /// The step that waits for the answer, where one alone runs that is the
    /// server's: Claude Code does not say which.
    fn step_of_server(&self, server: &str) -> Option<String> {
        let plain = |name: &str| name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect::<String>();
        let begins = format!("mcp__{}__", plain(server));
        let mut its = self.tools.values().filter(|tool| tool.name.starts_with(&begins));
        its.next().filter(|_| its.next().is_none()).map(|tool| tool.id.clone())
    }

    /// The person answered `card`: the server hears it.
    pub(super) fn server_answered(&mut self, card: &str, answer: &J) {
        let Some(asked) = self.asks.remove(card) else { return };
        self.answers(&asked.request, form::reply(answer), &J::Null);
        if answer.str("choice") != Some("done") {
            return self.asks_no_page(card);
        }
        if let Some(at) = self.pages.iter().position(|page| page.card == card) {
            self.pages[at].opened = true;
            self.page_told(at);
        }
    }

    /// The card is over without the page being opened.
    pub(super) fn asks_no_page(&mut self, card: &str) {
        self.pages.retain(|page| page.card != card);
    }

    /// A server says that what was to be done on its page is done there.
    pub(super) fn page_over(&mut self, frame: &J) {
        let of = |page: &Page| (Some(page.server.as_str()), Some(page.id.as_str())) == (frame.str("mcp_server_name"), frame.str("elicitation_id"));
        if let Some(at) = self.pages.iter().position(of) {
            self.pages[at].over = true;
            self.page_told(at);
        }
    }

    /// Says so once both are true, the person's word first.
    fn page_told(&mut self, at: usize) {
        if self.pages[at].opened && self.pages[at].over {
            let page = self.pages.remove(at);
            self.note("plain", &format!("Finished on the page of {}: {}", page.server, page.title), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::drive::Driver;

    fn claude() -> Claude {
        let mut claude = Claude::new("c1", "/tmp", "s1", None, None, None);
        claude.ready = true;
        claude
    }

    fn asked(id: &str, more: &str) -> String {
        format!(r#"{{"type":"control_request","request_id":"{id}","request":{{"subtype":"elicitation","mcp_server_name":"asker","message":"Sign in at the lab",{more}}}}}"#)
    }

    /// What it is told since the last look, each by its request and answer.
    fn told(claude: &mut Claude) -> Vec<String> {
        std::mem::take(&mut claude.held)
            .iter()
            .filter_map(|line| J::parse(line))
            .filter(|line| line.str("type") == Some("control_response"))
            .map(|line| {
                let response = line.get("response").cloned().unwrap_or_default();
                format!("{} {}", response.str("request_id").unwrap_or_default(), response.get("response").map(J::text).unwrap_or_default())
            })
            .collect()
    }

    fn items(claude: &mut Claude) -> Vec<J> {
        std::mem::take(&mut claude.events).into_iter().filter_map(|event| if let Event::Set(item) = event { Some(item) } else { None }).collect()
    }

    #[test]
    fn what_a_server_asks_is_a_card_whose_answer_the_server_gets_and_one_that_is_none_for_a_chat_is_told_no() {
        let mut claude = claude();
        claude.frame(&asked("r-1", r#""mode":"form","requested_schema":{"type":"object","properties":{"name":{"type":"string"}},"required":["name"]},"property_order":["name"]"#));
        let card = items(&mut claude).remove(0);
        assert_eq!((card.str("id"), card.str("of"), card.str("server"), card.str("state")), (Some("ask-r-1"), Some("form"), Some("asker"), Some("open")));
        assert!(!claude.answer(&card, &J::parse(r#"{"by":"Ada","form":{"name":"Ada"}}"#).unwrap()).unwrap());
        assert_eq!(told(&mut claude), [r#"r-1 {"action":"accept","content":{"name":"Ada"}}"#]);
        assert!(claude.answer(&card, &J::parse(r#"{"by":"Bo","choice":"decline"}"#).unwrap()).is_err());

        // One that a chat cannot show: a no at once, and the person reads it.
        claude.frame(&asked("r-2", r#""mode":"form","requested_schema":{"type":"object","properties":{},"required":["key"]}"#));
        assert_eq!(told(&mut claude), [r#"r-2 {"action":"decline"}"#]);
        assert_eq!(items(&mut claude)[0].str("text"), Some("asker asked for a form that a chat cannot show. It was declined."));

        // The turn was stopped: the card goes, and Claude Code answers itself.
        claude.frame(&asked("r-3", r#""mode":"form","requested_schema":{"type":"object","properties":{}}"#));
        claude.frame(r#"{"type":"control_cancel_request","request_id":"r-3"}"#);
        assert_eq!(items(&mut claude).last().unwrap().str("state"), Some("gone"));
        assert!(told(&mut claude).is_empty());
    }

    #[test]
    fn a_servers_page_is_said_to_be_done_once_it_was_opened_and_the_server_says_so_whichever_comes_first() {
        let over = r#"{"type":"system","subtype":"elicitation_complete","mcp_server_name":"asker","elicitation_id":"u1"}"#;
        let page = r#""mode":"url","url":"https://e.com/in","elicitation_id":"u1""#;
        let done = J::parse(r#"{"by":"Ada","choice":"done"}"#).unwrap();
        let notes = |claude: &mut Claude| items(claude).iter().filter(|item| item.str("kind") == Some("note")).filter_map(|item| item.str("text").map(str::to_owned)).collect::<Vec<_>>();
        for before in [false, true] {
            let mut claude = claude();
            claude.frame(&asked("r-1", page));
            let card = items(&mut claude).remove(0);
            assert_eq!((card.str("of"), card.str("url")), (Some("link"), Some("https://e.com/in")));
            if before {
                claude.frame(over);
                assert!(notes(&mut claude).is_empty());
            }
            claude.answer(&card, &done).unwrap();
            assert_eq!(told(&mut claude), [r#"r-1 {"action":"accept"}"#]);
            if !before {
                assert!(notes(&mut claude).is_empty());
                claude.frame(over);
            }
            assert_eq!(notes(&mut claude), ["Finished on the page of asker: Sign in at the lab"], "{before}");
            claude.frame(over);
            assert!(notes(&mut claude).is_empty());
        }
        // Declined, or another's: nothing.
        let mut claude = claude();
        claude.frame(&asked("r-1", page));
        let card = items(&mut claude).remove(0);
        claude.answer(&card, &J::parse(r#"{"by":"Ada","choice":"decline"}"#).unwrap()).unwrap();
        claude.frame(over);
        assert!(notes(&mut claude).is_empty());
    }
}
