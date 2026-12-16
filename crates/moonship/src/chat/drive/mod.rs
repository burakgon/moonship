//! What speaks with an agent, behind one narrow interface: the
//! conversation tells a driver what the person wants, and the driver
//! tells the conversation, as events, what the agent did. An agent is one
//! file beside this one.

pub mod acp;
pub mod claude;
pub mod codex;
pub mod pi;
pub mod process;

/// What a card says when the agent gave only part of what it asks to do.
pub const PARTIAL: &str = "The agent does not say more.";

use super::js::J;
use std::os::fd::RawFd;
use std::time::Instant;

/// What a driver tells the conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An item, new or whole again: the contract's shape, with `id` and
    /// `kind`; `at` and `turn` are given where the driver leaves them out.
    Set(J),
    /// Words added to an item's `text`, or output to its `out`.
    Grow { id: String, field: &'static str, text: String },
    Gone(Vec<String>),
    /// The agent has the user message with this id: it echoed or started it.
    Sent(String),
    /// The agent may have it: it was written and the agent was lost before
    /// it said.
    #[allow(dead_code)] // told by the agents' drivers
    Unsure(String),
    /// The agent will never read it: back to the head of the queue.
    #[allow(dead_code)] // told by the agents' drivers
    Unread(String),
    /// The running turn ended: done, stopped, failed or unknown.
    Ended(&'static str),
    /// What the driver knows of the state: `phase` (only starting,
    /// compacting or ended), `options`, `can`, `context`, `limit`,
    /// `signin`, `form`, `doing`. Merged into what it told before; a null
    /// takes a member back.
    State(J),
    /// The agent's own id of this conversation, for its resume.
    #[allow(dead_code)] // told by the agents' drivers
    Session(String),
}

/// A user message on its way to the agent.
#[derive(Debug)]
#[allow(dead_code)] // read by the agents' drivers
pub struct Message<'a> {
    pub id: &'a str,
    /// The client's key, a UUID: the agent's own id of the message where it
    /// takes one.
    pub key: &'a str,
    pub text: &'a str,
    pub files: &'a [J],
    /// Read at the agent's next step, inside the running turn.
    pub steer: bool,
}

pub trait Driver {
    /// Whether the agent works, in a turn or in the background: a chat
    /// is quiet only when not.
    fn busy(&self) -> bool {
        false
    }
    /// The chat has been quiet long enough: the agent's process ends, if it
    /// has one, and the next message starts it again. True if it had one.
    fn rest(&mut self) -> bool {
        false
    }
    /// The agent's own program, to go on in the Terminal: its process here
    /// is ended first, and proven gone.
    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("This agent cannot go on as a Terminal.".into())
    }
    /// Back from the Terminal: what was said there since the message with
    /// key `after`, as items.
    fn back(&mut self, _after: Option<&str>) -> Vec<J> {
        Vec::new()
    }
    /// The descriptors the program waits on for this driver.
    fn fds(&self) -> Vec<RawFd> {
        Vec::new()
    }
    /// One of `fds` can be read.
    fn ready(&mut self, _fd: RawFd) {}
    /// When the driver next wants `tick`.
    fn wake(&self) -> Option<Instant> {
        None
    }
    fn tick(&mut self, _now: Instant) {}
    fn events(&mut self) -> Vec<Event>;
    /// Gives the agent a message: true when this begins a turn.
    fn send(&mut self, message: &Message) -> Result<bool, String>;
    /// The person's answer to an ask, before the card closes.
    fn answer(&mut self, ask: &J, answer: &J) -> Result<(), String>;
    fn stop(&mut self, hard: bool) -> Result<(), String>;
    fn option(&mut self, id: &str, value: &J) -> Result<(), String>;
    fn act(&mut self, item: &J, action: &str) -> Result<(), String>;
    fn commands(&mut self) -> J {
        J::Arr(Vec::new())
    }
    /// compact, clear or form.
    fn control(&mut self, what: &str, request: &J) -> Result<(), String>;
    /// Ends the agent: the program is ending.
    fn end(&mut self) {}
}
