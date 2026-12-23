//! Which conversation an agent's own program shows in its Terminal, changed
//! from the chat that reads it: back to before a message, that undone, or a
//! new one. The conversation that was there is never cut. What goes on is a
//! copy of it, which the same program opens, and the old one stays whole, so
//! that Undo opens it again; no second program is ever started on one.
//!
//! The same for every agent: what is asked of its reader
//! ([`super::Driver::open`]), what the reader tells ([`super::Event::Copied`],
//! [`super::Event::Opened`]), and the words where it does not happen.

use crate::chat::js::J;

/// The word in the state's `can` that offers Edit from Here, with its Undo,
/// in the chat of a Terminal. Never `rewind`, which a chat with a program of
/// its own says: a window or a phone keeps what stands in its field by the
/// conversation's name, which changes here, and one of before would lose the
/// words it was just given back.
pub const BACK: &str = "back";

/// How long the agent's program may take at most until it shows what it was
/// asked for: then nothing is changed, and it is said so.
pub const MOST: std::time::Duration = std::time::Duration::from_secs(10);

/// What the agent's program is to show next.
#[derive(Debug, Clone, PartialEq)]
pub enum Open {
    /// A copy of its conversation up to before `message`, an item of the
    /// person's that began a turn. `previous` is the turn before it, as an
    /// item's id: none where it was the first, and a new conversation is
    /// what comes before that.
    Before { message: J, previous: Option<String> },
    /// The conversation `session`, which it showed before: Undo.
    Again { session: String },
    /// A new conversation, with nothing said in it.
    New,
}

/// Why the agent's program did not do what was asked of it, as the person
/// reads it, and the button that goes with the words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub why: String,
    pub offer: Option<Offer>,
}

/// The button beside the words of a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Show Terminal.
    Terminal,
    /// Set Up…: what the agent needs from Moonship first.
    SetUp,
}

impl Offer {
    /// As an answer and the state name it.
    pub fn word(self) -> &'static str {
        match self {
            Offer::Terminal => "terminal",
            Offer::SetUp => "set-up",
        }
    }
}

impl Refusal {
    pub fn new(why: impl Into<String>) -> Refusal {
        Refusal { why: why.into(), offer: None }
    }

    pub fn offering(why: impl Into<String>, offer: Offer) -> Refusal {
        Refusal { why: why.into(), offer: Some(offer) }
    }

    /// `why` and `offer`, as the state's `back` has them where the agent can
    /// go back in no message of the conversation, and why is known before
    /// one is pressed.
    pub fn json(&self) -> J {
        let told = J::obj().with("why", self.why.as_str());
        match self.offer {
            Some(offer) => told.with("offer", offer.word()),
            None => told,
        }
    }
}

impl Refusal {
    /// What `json` made, as a state has it.
    pub fn told(value: &J) -> Option<Refusal> {
        let offer = match value.str("offer") {
            Some("terminal") => Some(Offer::Terminal),
            Some("set-up") => Some(Offer::SetUp),
            _ => None,
        };
        Some(Refusal { why: value.str("why")?.to_owned(), offer })
    }
}

impl From<String> for Refusal {
    fn from(why: String) -> Refusal {
        Refusal::new(why)
    }
}

impl From<&str> for Refusal {
    fn from(why: &str) -> Refusal {
        Refusal::new(why)
    }
}

/// An answer runs in the Terminal.
pub fn works() -> Refusal {
    Refusal::new("It works now: stop it first.")
}

/// A question, a list or a pager stands over the prompt.
pub fn asks() -> Refusal {
    Refusal::new("Answer what it asks first.")
}

/// Words stand in the program's own prompt, and it cannot put them aside.
pub fn unsent() -> Refusal {
    Refusal::offering("There is unsent text in the Terminal's own prompt.", Offer::Terminal)
}

/// The end of the words where all is as it was.
pub const NOTHING: &str = " Nothing was changed.";

/// It was asked to go back and did not: the conversation, and the files, are
/// as they were.
pub fn not_back(agent: &str) -> Refusal {
    Refusal::new(format!("{agent} did not go back.{NOTHING}"))
}

/// It was asked to undo a going back and did not.
pub fn not_undone(agent: &str) -> Refusal {
    Refusal::new(format!("{agent} did not undo it.{NOTHING}"))
}

/// It did not take a command that a person can give there: New Conversation
/// and Compact.
pub fn in_the_terminal() -> Refusal {
    Refusal::offering("Do it in the Terminal.", Offer::Terminal)
}

/// What came before the message stands behind a summary, where the program
/// cannot go.
pub fn summed_up(agent: &str) -> Refusal {
    Refusal::new(format!("{agent} has summed up what came before this. Go back to a later message."))
}

/// The program is of before `version`, the first that can.
pub fn older(agent: &str, version: &str) -> Refusal {
    Refusal::offering(format!("Going back here needs {agent} {version} or newer."), Offer::Terminal)
}

/// The program began before Moonship gave it what it needs for this.
pub fn begun_before(agent: &str) -> Refusal {
    Refusal::new(format!("This {agent} began before Moonship could do this. Start it again to go back here."))
}

/// The person's settings, or their organisation's, keep Moonship's own part
/// out of the program, which takes the conversation back with `command`.
pub fn kept_out(agent: &str, command: &str) -> Refusal {
    Refusal::offering(format!("{agent}'s settings keep Moonship's mod out. Go back in the Terminal with {command}."), Offer::Terminal)
}

/// The program needs Moonship's extension, which the person has not set up.
pub fn needs_extension(agent: &str) -> Refusal {
    Refusal::offering(format!("Going back in {agent} needs Moonship's extension."), Offer::SetUp)
}

/// Something else is asked of the conversation while the program is to show
/// another.
pub const CHANGES: &str = "A moment: the conversation changes now.";

/// Undo after a message went.
pub const TOO_LATE: &str = "There is nothing to undo: a message went since.";

/// What the next reader of a conversation says where the going back in it
/// was never over: Moonship, or the computer, stopped in between.
pub const CUT_SHORT: &str = "Going back was cut short. The conversation is as it was.";
