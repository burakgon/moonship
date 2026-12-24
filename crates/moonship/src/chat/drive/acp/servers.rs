//! The person's MCP servers in a chat over ACP. An agent is given them as its
//! conversation is made or taken up, and at no other time: once the list says
//! something else it begins again before the next message, where it can take
//! its conversation up.
//!
//! Some answer nothing before every server did, a minute long where one never
//! does. A message waits five seconds for that; then the agent begins again
//! without them, and the next message tries it once more.
//!
//! Antigravity has them from a list of its own, and begins a turn whether
//! they are there or not. It writes down what tools a server has, each time
//! it starts: its first message waits for that, five seconds as well.

use super::{Acp, Event};
use crate::agents::Agent;
use crate::chat::drive::process::leaving;
use crate::chat::drive::servers::{Servers, WAIT};
use crate::chat::holds::servers::{Given, HELD, REFUSED};
use crate::chat::js::J;
use crate::mcp_list::given;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

#[derive(Debug, Default)]
pub(super) struct Told {
    servers: Servers,
    /// The agent takes addresses as well as commands, once it said so.
    addresses: bool,
    said: bool,
    /// It would open no conversation with them, and told the chat why.
    refused: bool,
    /// Its conversation was asked for with them, and it has not answered.
    opening: bool,
    /// Until when a message waits for that.
    until: Option<Instant>,
    /// This time it begins without them.
    without: bool,
    /// Its process was ended, and begins again once that is gone.
    again: bool,
    /// When its process began, and where Antigravity writes down the tools of
    /// those it has not begun yet, waited for until then.
    began: Option<SystemTime>,
    tools: Vec<[PathBuf; 2]>,
    tools_until: Option<Instant>,
    /// Those that did not come in time once: they may never, and are not
    /// waited for again.
    missed: Vec<[PathBuf; 2]>,
}

impl Acp {
    /// Whether the list gives the agent others than it has.
    fn servers_changed(&mut self) -> bool {
        let (who, folder, addresses) = (self.who, Path::new(&self.folder), self.told.addresses);
        self.told.servers.changed(|| given::to_an_acp_chat(who, folder, addresses))
    }

    /// Another process has none of them yet.
    pub(super) fn begins_without_servers(&mut self) {
        self.told.servers.none_yet();
        (self.told.opening, self.told.until, self.told.again) = (false, None, false);
        self.told.began = Some(SystemTime::now());
        self.told.tools.clear();
    }

    /// The servers its conversation is asked for with, by an agent that can
    /// do what `capabilities` say.
    pub(super) fn servers_for(&mut self, capabilities: &J) -> J {
        self.told.addresses = capabilities.get("mcpCapabilities").is_some_and(|can| can.flag("http"));
        self.told.said = true;
        let without = std::mem::take(&mut self.told.without);
        let none = J::Arr(Vec::new());
        if without || !self.servers_changed() || !self.told.servers.may_come() {
            return none;
        }
        let given = self.told.servers.give().clone();
        self.told.refused = false;
        if self.who == Agent::Antigravity {
            return none;
        }
        self.told.opening = true;
        // One that is shown as it is loaded would be shown twice.
        if self.prompt.is_some() && !self.replays_now() {
            self.told.until = Some(Instant::now() + WAIT);
        }
        given
    }

    fn replays_now(&self) -> bool {
        self.replay && !self.session.is_empty()
    }

    /// A message is given: from now on it waits.
    pub(super) fn waits_for_servers(&mut self) {
        if self.told.opening && self.told.until.is_none() && !self.replays_now() {
            self.told.until = Some(Instant::now() + WAIT);
        }
    }

    /// Its conversation is open, or could not be opened: whether it had been
    /// asked for with servers.
    pub(super) fn opened(&mut self) -> bool {
        self.told.until = None;
        std::mem::take(&mut self.told.opening)
    }

    /// It would not open a conversation with them: it is asked for one
    /// without, and not with these again.
    pub(super) fn refuses_servers(&mut self, why: &str) {
        self.told.servers.in_vain();
        self.told.servers.in_vain();
        self.told.refused = true;
        // It may say it with a part of what it was given.
        self.note("warn", &format!("{} did not take your MCP servers. It says: {}", self.title(), crate::mcp_list::client::without_any_key(why)));
    }

    /// Whether what it is given waits for the tools of Antigravity's servers.
    pub(super) fn waits_for_tools(&mut self) -> bool {
        if self.who != Agent::Antigravity || !self.told.servers.has_any() {
            return false;
        }
        self.told.tools = given::antigravitys_tools();
        self.told.tools.retain(|folders| !self.told.missed.contains(folders));
        self.told.tools_until = Some(Instant::now() + WAIT);
        self.tools_are_late()
    }

    /// Whether its conversation is open, though what it is given still waits.
    pub(super) fn is_open(&self) -> bool {
        self.ready || !self.told.tools.is_empty()
    }

    /// Whether one of them has not written down its tools since this process
    /// began.
    fn tools_are_late(&mut self) -> bool {
        let began = self.told.began;
        let new = |folder: &PathBuf| std::fs::metadata(folder).and_then(|folder| folder.modified()).is_ok_and(|at| began.is_none_or(|began| at >= began));
        self.told.tools.retain(|folders| !folders.iter().any(new));
        !self.told.tools.is_empty()
    }

    /// What its process has of them now.
    pub(super) fn has_servers(&self) -> Given {
        let none = match self.told.servers.may_come() {
            true => "",
            false if self.told.refused => REFUSED,
            false => HELD,
        };
        Given { now: self.process.as_ref().map(|_| self.told.servers.given().clone()), commands: self.told.said && !self.told.addresses, keeps: self.told.said && self.resume.is_none(), none, ..Given::default() }
    }

    pub(super) fn servers_wake(&self) -> Option<Instant> {
        if self.told.again {
            return Some(Instant::now() + Duration::from_millis(20));
        }
        self.process.as_ref()?;
        if self.told.tools.is_empty() { self.told.until } else { Some(Instant::now() + Duration::from_millis(100)) }
    }

    pub(super) fn servers_tick(&mut self, now: Instant) {
        if self.told.again && !leaving() {
            self.told.again = false;
            if let Err(why) = self.start() {
                self.note("bad", &why);
                self.lost_quietly();
            } else if let Some(process) = self.process.as_mut() {
                process.turn(true);
            }
        } else if self.process.is_some() && !self.told.tools.is_empty() {
            if !self.tools_are_late() {
                self.let_go();
            } else if self.told.tools_until.is_none_or(|until| now >= until) {
                self.told.missed.append(&mut self.told.tools);
                self.let_go();
            }
        } else if self.told.until.is_some_and(|until| now >= until) {
            self.begin_again_without_servers();
        }
    }

    /// Whether its process ended as a message waited for them.
    pub(super) fn lost_over_servers(&self) -> bool {
        self.told.opening && self.prompt.is_some() && !self.stopping
    }

    /// It did not answer in time, or its process ended over them: what it was
    /// given goes to the one that begins once this is gone.
    pub(super) fn begin_again_without_servers(&mut self) {
        let Some(mut process) = self.process.take() else { return };
        process.rest();
        (self.ready, self.loading, self.booted) = (false, false, None);
        let held: Vec<u64> = self.held.iter().filter_map(|line| line.num("id")).map(|id| id as u64).collect();
        self.pending.retain(|id, _| held.contains(id));
        self.told.servers.in_vain();
        (self.told.opening, self.told.until) = (false, None);
        (self.told.without, self.told.again) = (true, true);
    }

    /// Stopped before its process had begun again: whether that was so.
    pub(super) fn stopped_between_two(&mut self) -> bool {
        let between = std::mem::take(&mut self.told.again);
        if between {
            self.held.clear();
            self.pending.clear();
            if let Some((_, item, _)) = self.prompt.clone() {
                self.events.push(Event::NotSent(item));
            }
            self.end("stopped");
        }
        between
    }

    /// Whether it begins again before the next message, to have the servers
    /// the list gives it now.
    pub(super) fn begins_with_others(&mut self) -> bool {
        self.process.is_some() && self.ready && self.servers_changed() && self.told.servers.may_come()
    }
}
