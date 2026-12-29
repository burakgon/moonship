//! The person's MCP servers in a chat with Claude Code. It is told them in
//! its pipe, by the request its SDK has for that (`mcp_set_servers`): as it
//! begins, and before a message whenever the list gives it others. What comes
//! with its arguments could not be taken away again.
//!
//! Claude Code reads nothing more until each of them has answered or half a
//! minute is over: no message, and nothing that a panel asks. Who waits for
//! that waits five seconds at most, and once (`drive::servers`): its program,
//! which has read nothing of that, begins again without them then.

use super::{Claude, Event};
use crate::chat::drive::process::leaving;
use crate::chat::drive::servers::{Servers, WAIT};
use crate::chat::holds::servers::{Given, HELD, REFUSED};
use crate::chat::js::J;
use crate::mcp_list::given;
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub(super) struct Told {
    servers: Servers,
    /// The request it has not answered yet.
    asked: Option<Asked>,
    /// When it is told them once more, if it is quiet then.
    due: Option<Instant>,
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
    since: Instant,
    /// Until when somebody waits; none while nobody does.
    until: Option<Instant>,
    /// What goes on in the background would end with its program: it is
    /// waited for as long as it takes.
    patient: bool,
}

impl Claude {
    /// Another run of its program has none of them yet.
    pub(super) fn begins_without_servers(&mut self) {
        self.told.servers.none_yet();
        (self.told.asked, self.told.due, self.told.again) = (None, None, false);
        self.starts_no_more();
    }

    /// Whether it began, and reads what it is given once it has answered for
    /// the servers.
    pub(super) fn reads_later(&self) -> bool {
        self.told.asked.is_some()
    }

    /// Tells it the servers, where the list gives it others than it has: it
    /// is given nothing else until it has answered. They came in vain for
    /// somebody already where only the `quiet` is theirs.
    fn tell_servers(&mut self, quiet: bool) {
        let folder = Path::new(&self.folder);
        if !self.told.servers.changed(|| given::to_claudes_chat(folder)) || !(quiet || self.told.servers.are_waited_for()) {
            return;
        }
        let servers = match self.told.servers.give() {
            J::Null => J::obj(),
            servers => servers.clone(),
        };
        self.starts_with(&servers);
        self.control("mcp_set_servers", J::obj().with("servers", servers));
        self.ready = false;
        let patient = self.background || !self.behind.is_empty();
        self.told.asked = Some(Asked { id: format!("m{}", self.requests), since: Instant::now(), until: None, patient });
        if self.working || self.panels_wait() {
            self.waits_for_servers();
        }
    }

    /// It answered `initialize`: it is told the servers first.
    pub(super) fn told_at_its_start(&mut self) {
        self.tell_servers(false);
    }

    /// A message is to begin a turn.
    pub(super) fn told_before_a_message(&mut self) {
        self.told.due = None;
        if self.ready {
            self.tell_servers(false);
        }
    }

    /// Somebody waits from now on, with a message or at a panel.
    pub(super) fn waits_for_servers(&mut self) {
        let wait = if self.told.servers.are_waited_for() { WAIT } else { Duration::ZERO };
        if let Some(asked) = self.told.asked.as_mut().filter(|asked| !asked.patient && asked.until.is_none()) {
            asked.until = Some(Instant::now() + wait);
        }
    }

    /// Nobody waits any more: where they came in vain it is told them once
    /// more, if it stays quiet.
    pub(super) fn servers_are_due(&mut self) {
        self.told.due = self.told.servers.come_after().map(|quiet| Instant::now() + quiet);
    }

    /// Whether nothing of it runs, nobody waits, and none of its work would
    /// end with its program.
    fn is_quiet(&self) -> bool {
        self.ready && !self.working && !self.background && self.behind.is_empty() && !self.panels_wait()
    }

    /// Whether `response` answers for the servers: what was held goes then.
    /// That one of them does not work is its panel's to tell; a refusal of
    /// them all ends nothing, and is said once.
    pub(super) fn heard_of_servers(&mut self, response: &J) -> bool {
        let Some(asked) = self.told.asked.take_if(|asked| response.str("request_id") == Some(&asked.id)) else { return false };
        let answer = response.get("response").unwrap_or(&J::Null);
        self.told.takes_none = response.str("subtype") == Some("error");
        self.told.not_taken = not_taken(answer);
        self.told.servers.came(asked.since.elapsed(), silent(answer));
        if self.told.takes_none && !std::mem::replace(&mut self.told.refused, true) {
            let why = response.str("error").unwrap_or_default();
            // One that does not know the request names it.
            let words = if why.contains("mcp_set_servers") { "Update Claude Code to give it your MCP servers.".to_owned() } else { format!("Claude Code did not take your MCP servers. It says: {}", crate::mcp_list::client::without_any_key(why)) };
            self.note("warn", words.trim_end_matches([' ', ':']), None);
        }
        self.starts_with(&J::Null);
        self.let_go();
        true
    }

    /// What its program has of them now.
    pub(super) fn has_servers(&self) -> Given {
        let none = if self.told.takes_none {
            REFUSED
        } else if self.told.servers.stay_away() {
            HELD
        } else {
            ""
        };
        let now = self.process.as_ref().map(|_| if none.is_empty() { self.told.servers.given().clone() } else { J::Null });
        let silent = self.told.servers.silent().iter().map(|name| (name.clone(), LEFT_OUT.to_owned()));
        Given { now, none, refused: self.told.not_taken.iter().cloned().chain(silent).collect(), ..Given::default() }
    }

    pub(super) fn servers_wake(&self) -> Option<Instant> {
        if self.told.again {
            return Some(Instant::now() + Duration::from_millis(20));
        }
        let due = self.told.due.filter(|_| self.is_quiet());
        self.told.asked.as_ref().and_then(|asked| asked.until).filter(|_| self.process.is_some()).or(due)
    }

    pub(super) fn servers_tick(&mut self, now: Instant) {
        if self.told.again {
            if !leaving() {
                self.begins_again();
            }
        } else if self.servers_wake().is_some_and(|at| now >= at) {
            if self.told.asked.is_some() {
                self.begin_again_without_servers();
            } else {
                self.told.due = None;
                self.tell_servers(true);
            }
        }
    }

    /// They did not answer in time, or its program ended over them: it read
    /// nothing of what it was given since, which goes to the one that begins
    /// once this is gone.
    pub(super) fn begin_again_without_servers(&mut self) {
        let Some(mut process) = self.process.take() else { return };
        self.panels_lost_but_held();
        process.rest();
        self.stop_behind();
        self.ready = false;
        self.booted = None;
        self.told.asked = None;
        self.told.servers.in_vain();
        self.starts_no_more();
        self.told.again = true;
    }

    fn begins_again(&mut self) {
        let held = std::mem::take(&mut self.held);
        let began = self.start();
        self.told.again = false;
        if let Err(why) = &began {
            self.note("bad", why, None);
        }
        let Some(process) = self.process.as_mut() else {
            self.panels_lost();
            if self.working {
                self.not_sent(held, "failed");
            }
            return;
        };
        self.held = held;
        if self.working {
            process.turn(true);
        } else {
            self.servers_are_due();
        }
    }

    /// Whether its program ended before it had answered for the servers.
    pub(super) fn lost_over_servers(&self) -> bool {
        !self.stopping && self.told.asked.is_some()
    }

    /// Stopped while its program has read nothing of the turn's message, as it
    /// starts or waits for the servers: whether that was so. The message is
    /// the person's again, and what else was held goes on waiting.
    pub(super) fn takes_the_message_back(&mut self) -> bool {
        let (messages, held): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held).into_iter().partition(|line| line.starts_with(r#"{"type":"user""#));
        self.held = held;
        if messages.is_empty() {
            return false;
        }
        if !self.panels_wait() {
            self.told.again = false;
            if let Some(asked) = self.told.asked.as_mut() {
                asked.until = None;
            }
        }
        self.not_sent(messages, "stopped");
        true
    }

    /// Nothing begins again by itself any more.
    pub(super) fn begins_no_more(&mut self) {
        (self.told.asked, self.told.due) = (None, None);
        if std::mem::take(&mut self.told.again) {
            self.panels_lost();
            self.held.clear();
        }
    }

    /// The turn ends before its message was read, and `messages` are still the
    /// person's to send.
    pub(super) fn not_sent(&mut self, messages: Vec<String>, how: &'static str) {
        // The last first: each has what it took along back before those that
        // came after it.
        let uuids: Vec<String> = messages.iter().filter_map(|line| J::parse(line)?.str("uuid").map(str::to_owned)).collect();
        for uuid in uuids.iter().rev() {
            self.ran_comes_back(uuid);
        }
        for uuid in uuids {
            if let Some((item, _)) = self.sent.remove(&uuid) {
                self.events.push(Event::NotSent(item));
            }
        }
        self.end(how);
    }
}

/// Why it is not given one that never answered it.
const LEFT_OUT: &str = "It did not answer Claude Code within half a minute, so this chat goes on without it.";

/// Those that `answer` names as not taken, though the others were: a rule of
/// an organization is against them. One that has no connection is taken, and
/// says so itself.
fn not_taken(answer: &J) -> Vec<(String, String)> {
    let errors = answer.get("errors").map(J::members).unwrap_or_default();
    let ruled = |why: &str| why.to_lowercase().contains("polic");
    errors.iter().filter(|(_, why)| why.as_str().is_some_and(ruled)).map(|(name, _)| (name.clone(), "Your organization does not allow Claude Code this server.".to_owned())).collect()
}

/// Those that `answer` names as silent until its time for them was over.
fn silent(answer: &J) -> Vec<String> {
    let code = |name: &str| answer.get("error_codes").and_then(|codes| codes.str(name));
    let errors = answer.get("errors").map(J::members).unwrap_or_default();
    errors.iter().filter(|(name, why)| code(name) == Some("CONNECT_TIMEOUT") || why.as_str().is_some_and(|why| why.contains("timed out"))).map(|(name, _)| name.clone()).collect()
}
