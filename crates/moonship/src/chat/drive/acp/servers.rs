//! The person's MCP servers in a chat over ACP. An agent is given them as its
//! conversation is made or taken up, and at no other time: once the list says
//! something else it begins again before the next message, where it can take
//! its conversation up.
//!
//! Some answer nothing before every server did, a minute long where one never
//! does. A message waits five seconds for that, and once
//! (`drive::servers`): the agent begins again without them then, and once
//! more with them in the quiet after a turn.
//!
//! Antigravity has them from a list of its own, and begins a turn whether
//! they are there or not. It writes down what tools a server has, each time
//! it starts: its first message waits for that, five seconds as well.

use super::{Acp, Event};
use crate::agents::Agent;
use crate::chat::drive::Driver;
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
    /// Why it opened no conversation with them, until it has opened one
    /// without; and whether that was said in the chat.
    why: Option<String>,
    refused: bool,
    /// Since when its conversation is asked for with them, until it answers.
    opening: Option<Instant>,
    /// Until when a message waits for that.
    until: Option<Instant>,
    /// This time it begins without them.
    without: bool,
    /// Its process was ended, and begins again once that is gone.
    again: bool,
    /// When it does so to have them once more, if it is quiet then; and
    /// whether it begins so, with nobody waiting for it.
    due: Option<Instant>,
    quietly: bool,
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
        self.told.quietly = std::mem::take(&mut self.told.again) && self.prompt.is_none();
        (self.told.opening, self.told.until, self.told.due) = (None, None, None);
        self.told.began = Some(SystemTime::now());
        self.told.tools.clear();
    }

    /// Whether it begins while nobody waits for it, as after a turn: nothing
    /// of that is shown.
    pub(super) fn begins_quietly(&self) -> bool {
        self.told.quietly
    }

    /// The servers its conversation is asked for with, by an agent that can
    /// do what `capabilities` say.
    pub(super) fn servers_for(&mut self, capabilities: &J) -> J {
        self.told.addresses = capabilities.get("mcpCapabilities").is_some_and(|can| can.flag("http"));
        self.told.said = true;
        let without = std::mem::take(&mut self.told.without);
        let none = J::Arr(Vec::new());
        // Those that came in vain come only while nobody waits.
        let quiet = !without && self.prompt.is_none();
        if !self.servers_changed() || !(self.told.servers.are_waited_for() || quiet && self.told.servers.come_after().is_some()) {
            return none;
        }
        let given = self.told.servers.give().clone();
        self.told.refused = false;
        if self.who == Agent::Antigravity {
            return none;
        }
        self.told.opening = Some(Instant::now());
        if self.prompt.is_none() {
            self.nobody_waits();
        }
        self.waits_for_servers();
        given
    }

    /// However long it needs to begin, the chat is quiet meanwhile.
    fn nobody_waits(&mut self) {
        self.events.push(Event::State(J::obj().with("phase", J::Null)));
    }

    /// Whether its conversation is shown as it is loaded: it would be shown
    /// twice if it began again then.
    fn replays_now(&self) -> bool {
        self.replay && !self.session.is_empty()
    }

    /// A message waits from now on, if one was given.
    pub(super) fn waits_for_servers(&mut self) {
        if self.told.opening.is_some() && self.told.until.is_none() && self.prompt.is_some() && !self.replays_now() {
            let wait = if self.told.servers.are_waited_for() { WAIT } else { Duration::ZERO };
            self.told.until = Some(Instant::now() + wait);
        }
    }

    /// Whether it waits for them alone, and nobody for it.
    pub(super) fn opens_quietly(&self) -> bool {
        self.told.opening.is_some() || self.told.quietly
    }

    /// Its conversation is open, or could not be opened: since when it had
    /// been asked for with servers, if it had.
    pub(super) fn opened(&mut self) -> Option<Instant> {
        (self.told.until, self.told.quietly) = (None, false);
        self.told.opening.take()
    }

    /// A turn is over: where they came in vain it begins again to have them,
    /// if it stays quiet.
    pub(super) fn servers_are_due(&mut self) {
        self.told.due = self.told.servers.come_after().map(|quiet| Instant::now() + quiet);
    }

    /// Whether nothing of it runs, and nobody waits for it.
    fn is_quiet(&self) -> bool {
        self.ready && self.prompt.is_none() && self.own.is_none() && self.asks.is_empty() && !self.helpers.works()
    }

    /// It would not open a conversation with them: it is asked for one
    /// without. Where it opens that, they were the reason.
    pub(super) fn opens_without_servers(&mut self, why: String) {
        self.told.servers.in_vain();
        self.told.why = Some(why);
        self.open(J::Arr(Vec::new()));
    }

    /// Its conversation is `open`, or cannot be opened: with the servers it
    /// was asked for with `since`, if it was.
    pub(super) fn has_opened(&mut self, since: Option<Instant>, open: bool) {
        match (since, self.told.why.take()) {
            (Some(since), _) if open => self.told.servers.came(since.elapsed(), Vec::new()),
            (None, Some(why)) if open => self.refuses_servers(&why),
            _ => {}
        }
    }

    /// It takes none of them, and is not given these again.
    fn refuses_servers(&mut self, why: &str) {
        self.told.servers.refused();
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
        let none = match self.told.servers.stay_away() {
            false => "",
            true if self.told.refused => REFUSED,
            true => HELD,
        };
        let now = self.process.as_ref().map(|_| if none.is_empty() { self.told.servers.given().clone() } else { J::Null });
        Given { now, commands: self.told.said && !self.told.addresses, keeps: self.told.said && self.resume.is_none(), none, ..Given::default() }
    }

    pub(super) fn servers_wake(&self) -> Option<Instant> {
        if self.told.again {
            return Some(Instant::now() + Duration::from_millis(20));
        }
        self.process.as_ref()?;
        let until = if self.told.tools.is_empty() { self.told.until } else { Some(Instant::now() + Duration::from_millis(100)) };
        until.or(self.told.due.filter(|_| self.is_quiet()))
    }

    pub(super) fn servers_tick(&mut self, now: Instant) {
        if self.told.again && !leaving() {
            let began = self.start();
            self.told.again = false;
            if let Err(why) = began {
                self.note("bad", &why);
                self.lost_quietly();
            } else if let Some(process) = self.process.as_mut().filter(|_| self.prompt.is_some()) {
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
        } else if self.told.due.is_some_and(|due| now >= due) && self.is_quiet() {
            self.told.due = None;
            self.told.again = self.servers_changed() && self.rest();
        }
    }

    /// Whether its process ended before it had opened a conversation with
    /// them.
    pub(super) fn lost_over_servers(&self) -> bool {
        self.told.opening.is_some() && !self.stopping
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
        (self.told.opening, self.told.until) = (None, None);
        (self.told.without, self.told.again) = (true, true);
    }

    /// Stopped while it was given nothing of the turn's message, as it starts
    /// or waits for the servers: whether that was so. The message is the
    /// person's again.
    pub(super) fn takes_the_message_back(&mut self) -> bool {
        let Some((id, item, _)) = self.prompt.clone() else { return false };
        let is_it = |line: &J| line.num("id") == Some(id as f64);
        if !self.held.iter().any(is_it) {
            return false;
        }
        self.held.retain(|line| !is_it(line));
        self.pending.remove(&id);
        (self.told.until, self.told.again) = (None, false);
        self.events.push(Event::NotSent(item));
        self.end("stopped");
        self.nobody_waits();
        true
    }

    /// Whether it begins again before the next message, to have the servers
    /// the list gives it now.
    pub(super) fn begins_with_others(&mut self) -> bool {
        self.process.is_some() && self.ready && self.servers_changed() && self.told.servers.are_waited_for()
    }
}
