//! The person's MCP servers in a chat with Claude Code. It is told them in
//! its pipe, by the request its SDK has for that (`mcp_set_servers`): as it
//! begins, and before a message whenever the list gives it others. What comes
//! with its arguments could not be taken away again.
//!
//! Claude Code reads nothing more until each of them has answered or half a
//! minute is over. A message waits five seconds for that. Then its program,
//! which has read nothing of the message, begins again without them, and is
//! told them once that turn is over: from then on they are there.

use super::{Claude, Event};
use crate::chat::drive::servers::{Servers, WAIT};
use crate::chat::holds::servers::{Given, REFUSED};
use crate::chat::js::J;
use crate::mcp_list::given;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Default)]
pub(super) struct Told {
    servers: Servers,
    /// The request it has not answered yet.
    asked: Option<Asked>,
    /// It is told them only once a turn is over.
    after_a_turn: bool,
    /// Its program was ended, and begins again once that is gone.
    again: bool,
    /// That it does not take them was said in this chat.
    refused: bool,
    /// Whether it took none the last time, and those it did not take then,
    /// each with why.
    takes_none: bool,
    not_taken: Vec<(String, String)>,
}

#[derive(Debug)]
struct Asked {
    id: String,
    /// Until when a message waits; none while none does, and where it waits
    /// as long as it takes.
    until: Option<Instant>,
    patient: bool,
}

impl Claude {
    /// Another run of its program has none of them yet.
    pub(super) fn begins_without_servers(&mut self) {
        self.told.servers.none_yet();
        self.told.asked = None;
        self.told.again = false;
    }

    /// Whether it began, and reads what it is given once it has answered for
    /// the servers.
    pub(super) fn reads_later(&self) -> bool {
        self.told.asked.is_some()
    }

    /// Tells it the servers, where the list gives it others than it has: it
    /// is given nothing else until it has answered. With `patient` a message
    /// waits for that as long as it takes.
    pub(super) fn tell_servers(&mut self, patient: bool) {
        let folder = Path::new(&self.folder);
        if !self.told.servers.changed(|| given::to_claudes_chat(folder)) {
            return;
        }
        let servers = match self.told.servers.give() {
            J::Null => J::obj(),
            servers => servers.clone(),
        };
        self.control("mcp_set_servers", J::obj().with("servers", servers));
        self.ready = false;
        let until = (self.working && !patient).then(|| Instant::now() + WAIT);
        self.told.asked = Some(Asked { id: format!("m{}", self.requests), until, patient });
    }

    /// It answered `initialize`: it is told the servers first, unless they
    /// held a message up already.
    pub(super) fn told_at_its_start(&mut self) {
        if !self.told.after_a_turn {
            self.tell_servers(false);
        }
    }

    /// A message is to begin a turn. What goes on in the background would end
    /// with its program, so that is waited for however long it takes.
    pub(super) fn told_before_a_message(&mut self) {
        if self.ready && !self.told.after_a_turn {
            self.tell_servers(self.background || !self.behind.is_empty());
        }
    }

    /// The message is given: it waits from now on.
    pub(super) fn waits_for_servers(&mut self) {
        if let Some(asked) = self.told.asked.as_mut().filter(|asked| !asked.patient && asked.until.is_none()) {
            asked.until = Some(Instant::now() + WAIT);
        }
    }

    /// A turn is over: it is told them now where a message could not wait.
    pub(super) fn told_after_a_turn(&mut self) {
        if self.ready && std::mem::take(&mut self.told.after_a_turn) {
            self.tell_servers(true);
        }
    }

    /// Whether `response` answers for the servers: what was held goes then.
    /// That one of them does not work is its panel's to tell; a refusal of
    /// them all ends nothing, and is said once.
    pub(super) fn heard_of_servers(&mut self, response: &J) -> bool {
        if self.told.asked.as_ref().is_none_or(|asked| response.str("request_id") != Some(&asked.id)) {
            return false;
        }
        self.told.asked = None;
        self.told.takes_none = response.str("subtype") == Some("error");
        self.told.not_taken = not_taken(response.get("response").unwrap_or(&J::Null));
        if self.told.takes_none && !std::mem::replace(&mut self.told.refused, true) {
            let why = response.str("error").unwrap_or_default();
            // One that does not know the request names it.
            let words = if why.contains("mcp_set_servers") { "Update Claude Code to give it your MCP servers.".to_owned() } else { format!("Claude Code did not take your MCP servers. It says: {}", crate::mcp_list::client::without_any_key(why)) };
            self.note("warn", words.trim_end_matches([' ', ':']), None);
        }
        self.let_go();
        true
    }

    /// What its program has of them now.
    pub(super) fn has_servers(&self) -> Given {
        let none = if self.told.takes_none { REFUSED } else { "" };
        let now = self.process.as_ref().map(|_| if self.told.takes_none { J::Null } else { self.told.servers.given().clone() });
        Given { now, none, refused: self.told.not_taken.clone(), ..Given::default() }
    }

    pub(super) fn servers_wake(&self) -> Option<Instant> {
        if self.told.again {
            return Some(Instant::now() + std::time::Duration::from_millis(20));
        }
        self.process.as_ref().and(self.told.asked.as_ref())?.until
    }

    pub(super) fn servers_tick(&mut self, now: Instant) {
        if self.told.again && !crate::chat::drive::process::leaving() {
            self.told.again = false;
            let held = std::mem::take(&mut self.held);
            match self.start() {
                Ok(()) if self.process.is_some() => {
                    self.held = held;
                    if let Some(process) = self.process.as_mut() {
                        process.turn(true);
                    }
                }
                Ok(()) => self.not_sent("failed"),
                Err(why) => {
                    self.note("bad", &why, None);
                    self.not_sent("failed");
                }
            }
        } else if self.servers_wake().is_some_and(|until| now >= until) {
            self.begin_again_without_servers();
        }
    }

    /// They did not answer in time, or its program ended over them: it read
    /// nothing of what it was given since, which goes to the one that begins
    /// once this is gone.
    pub(super) fn begin_again_without_servers(&mut self) {
        let Some(mut process) = self.process.take() else { return };
        self.panels_lost_but_held();
        process.rest();
        self.ready = false;
        self.booted = None;
        self.told.asked = None;
        self.told.after_a_turn = true;
        self.told.again = true;
    }

    /// Whether its program ended as a message waited for the servers.
    pub(super) fn lost_over_servers(&self) -> bool {
        self.working && !self.stopping && self.told.asked.is_some()
    }

    /// Stopped before its program had begun again: whether that was so.
    pub(super) fn stopped_between_two(&mut self) -> bool {
        let between = std::mem::take(&mut self.told.again);
        if between {
            self.not_sent("stopped");
        }
        between
    }

    /// What was held for it goes to nobody: the message is still the
    /// person's to send.
    fn not_sent(&mut self, how: &'static str) {
        self.held.clear();
        let items: Vec<String> = self.sent.drain().map(|(_, (item, _))| item).collect();
        self.events.extend(items.into_iter().map(Event::NotSent));
        self.end(how);
    }
}

/// Those that `answer` names as not taken, though the others were: a rule of
/// an organization is against them. One that has no connection is taken, and
/// says so itself.
fn not_taken(answer: &J) -> Vec<(String, String)> {
    let errors = answer.get("errors").map(J::members).unwrap_or_default();
    let ruled = |why: &str| why.to_lowercase().contains("polic");
    errors.iter().filter(|(_, why)| why.as_str().is_some_and(ruled)).map(|(name, _)| (name.clone(), "Your organization does not allow Claude Code this server.".to_owned())).collect()
}
