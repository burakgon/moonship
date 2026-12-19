//! What speaks with an agent, behind one narrow interface: the
//! conversation tells a driver what the person wants, and the driver
//! tells the conversation, as events, what the agent did. An agent is one
//! file beside this one.

pub mod acp;
pub mod antigravity;
pub mod asks;
pub mod back;
pub mod calls;
pub mod claude;
pub mod codex;
pub mod process;
pub mod follow;
pub mod join;
pub mod dialect;
pub mod pi;
pub mod prompt;
pub mod setup;
pub mod socket;
pub mod transcript;
pub mod watch;

/// A step: its verb, what it is called while it is done and after, what it
/// is about, and how far it is.
fn step(verb: &str, titles: (&str, &str), what: &str, state: &str) -> J {
    let title = if state == "doing" { titles.0 } else { titles.1 };
    J::obj().with("kind", "step").with("verb", verb).with("title", title).with("what", what).with("state", state)
}

/// The first line of something longer, as of what a sub-agent is told.
fn line(text: &str) -> &str {
    text.trim().lines().next().unwrap_or_default()
}

/// A command without the `cd` into the chat's own folder it begins with,
/// as agents write in front of nearly every command in a worktree:
/// `cd "/…/orbit" && python3 -m unittest` is `python3 -m unittest`. Also
/// `cd "$(git rev-parse --show-toplevel)"`, quoted or not, before `&&` or
/// `;`. None when it begins otherwise.
pub fn short(command: &str, folder: &str) -> Option<String> {
    let rest = command.trim_start().strip_prefix("cd")?;
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let rest = rest.trim_start();
    // The folder named, as the shell reads it.
    let (target, after) = if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        (quoted[..end].to_owned(), &quoted[end + 1..])
    } else if let Some(quoted) = rest.strip_prefix('\'') {
        let end = quoted.find('\'')?;
        (quoted[..end].to_owned(), &quoted[end + 1..])
    } else if rest.starts_with("$(") {
        let end = rest.find(')')?;
        (rest[..=end].to_owned(), &rest[end + 1..])
    } else {
        let mut target = String::new();
        let mut chars = rest.char_indices();
        let mut end = rest.len();
        while let Some((at, c)) = chars.next() {
            match c {
                '\\' => target.extend(chars.next().map(|(_, c)| c)),
                ' ' | '\t' | ';' | '&' => {
                    end = at;
                    break;
                }
                c => target.push(c),
            }
        }
        (target, &rest[end..])
    };
    let after = after.trim_start();
    let after = after.strip_prefix("&&").or_else(|| after.strip_prefix(';'))?.trim_start();
    if after.is_empty() {
        return None;
    }
    let ours = |path: &str| {
        let path = path.trim_end_matches('/');
        let folder = folder.trim_end_matches('/');
        let bare = |p: &str| p.strip_prefix("/private").filter(|p| p.starts_with("/tmp") || p.starts_with("/var")).unwrap_or(p).to_owned();
        !folder.is_empty() && bare(path) == bare(folder)
    };
    (target == "$(git rev-parse --show-toplevel)" || ours(&target)).then(|| after.to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_command_is_named_without_going_into_the_chats_own_folder_first() {
        let folder = "/private/tmp/ml/Moonship Workspaces/orbit-05598913/write-a-function";
        let short = |command: &str| super::short(command, folder);
        assert_eq!(short(&format!("cd \"{folder}\" && python3 -m unittest discover -s tests")).as_deref(), Some("python3 -m unittest discover -s tests"));
        assert_eq!(short("cd '/tmp/ml/Moonship Workspaces/orbit-05598913/write-a-function/'; ls -la").as_deref(), Some("ls -la"));
        assert_eq!(short("cd /private/tmp/ml/Moonship\\ Workspaces/orbit-05598913/write-a-function && git status").as_deref(), Some("git status"));
        assert_eq!(short("cd \"$(git rev-parse --show-toplevel)\" && cargo test").as_deref(), Some("cargo test"));
        assert_eq!(short("cd $(git rev-parse --show-toplevel); cargo test").as_deref(), Some("cargo test"));
        // Another folder, a cd alone, or no cd: as it is.
        assert_eq!(short("cd /tmp && ls"), None);
        assert_eq!(short(&format!("cd \"{folder}\"")), None);
        assert_eq!(short("cdk deploy && ls"), None);
        assert_eq!(short("python3 -m unittest"), None);
    }
}

/// The value of member `name` in a line that does not read as JSON, found
/// by its text: a string's or a number's. So that a request that cannot be
/// read is still answered, and nothing waits for ever.
pub fn scanned(line: &str, name: &str) -> Option<J> {
    let at = line.find(&format!("\"{name}\""))? + name.len() + 2;
    let rest = line[at..].trim_start().strip_prefix(':')?.trim_start();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        return Some(J::Str(quoted[..end].to_owned()));
    }
    let number: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
    number.parse::<f64>().ok().map(J::Num)
}

/// Whether the agent may start in its folder, and the card that asks the
/// person where neither the agent's record nor Moonship's says so.
#[derive(Debug)]
pub struct Gate {
    agent: crate::chat::trust::Agent,
    name: &'static str,
    folder: std::path::PathBuf,
    config: Option<std::path::PathBuf>,
    open: bool,
    card: Option<String>,
    asked: u32,
}

impl Gate {
    pub fn new(agent: crate::chat::trust::Agent, name: &'static str, folder: &str, config: Option<std::path::PathBuf>) -> Gate {
        let folder = std::path::PathBuf::from(folder);
        let open = crate::chat::trust::trusted(agent, &folder, config.as_deref());
        Gate { agent, name, folder, config, open, card: None, asked: 0 }
    }

    /// Whether the agent may start.
    pub fn open(&self) -> bool {
        self.open
    }

    /// The card to set, if the folder is not trusted by now and no card
    /// asks already.
    pub fn ask(&mut self) -> Option<J> {
        if self.open || self.card.is_some() {
            return None;
        }
        if crate::chat::trust::trusted(self.agent, &self.folder, self.config.as_deref()) {
            self.open = true;
            return None;
        }
        self.asked += 1;
        let id = format!("trust-{}-{}", self.asked, &crate::chat::journal_id()[..8]);
        self.card = Some(id.clone());
        let shown = crate::chat::trust::shown(&self.folder);
        Some(
            J::obj()
                .with("id", id)
                .with("kind", "ask")
                .with("of", "allow")
                .with("title", "Do you trust this folder?")
                .with("trust", true)
                .with("what", shown.display().to_string())
                .with("why", format!("{} can read, change and run files here, and settings kept in the folder can run commands without asking.", self.name))
                .with("choices", J::Arr(vec![J::obj().with("id", "trust").with("name", "Trust and Go On").with("main", true), J::obj().with("id", "deny").with("name", "Don’t Trust").with("no", true)]))
                .with("state", "open"),
        )
    }

    /// The person's answer, if `ask` is this gate's card: whether they
    /// trust the folder. A yes is kept for the next chat there.
    pub fn answer(&mut self, ask: &str, choice: &str) -> Option<bool> {
        if self.card.as_deref() != Some(ask) {
            return None;
        }
        self.card = None;
        let yes = choice == "trust";
        if yes {
            let _ = crate::chat::trust::remember(&crate::chat::trust::shown(&self.folder));
            self.open = true;
        }
        Some(yes)
    }

    /// What the chat says after a no.
    pub fn refused(&self) -> J {
        J::obj()
            .with("id", format!("note-untrusted-{}", self.asked))
            .with("kind", "note")
            .with("tone", "bad")
            .with("text", format!("{} was not started. Its folder is not trusted.", self.name))
    }
}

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
    Unsure(String),
    /// The agent will never read it: back to the head of the queue.
    Unread(String),
    /// It was never given to the agent, whose process did not start: it
    /// failed, and may be sent again.
    NotSent(String),
    /// The agent will not start: every message waiting for it failed.
    NotStarted,
    /// The running turn ended: done, stopped, failed or unknown.
    Ended(&'static str),
    /// What the driver knows of the state: `phase` (only starting,
    /// compacting or ended), `options`, `can`, `context`, `limit`,
    /// `signin`, `form`, `doing`. Merged into what it told before; a null
    /// takes a member back.
    State(J),
    /// The agent's own id of this conversation, for its resume.
    Session(String),
    /// What the chat now goes on with, as if the person had chosen it:
    /// the mode Claude went back to after an approved plan.
    Chosen(&'static str, String),
    /// A change to the chat's head, on the disk before the next tick: how
    /// many times a new workspace's setup began and ended.
    Head(J),
    /// The answer to a request of a panel's that the driver took to answer
    /// later (`Driver::asks`, 0.29): its key, and what it says or why not.
    Answer(String, Result<J, String>),
}

/// A user message on its way to the agent.
#[derive(Debug)]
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

/// Why what a person said or chose isn't taken where a conversation goes on
/// in its Terminal.
pub const ELSEWHERE: &str = "The Terminal shows something else now.";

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
    /// Whether its turn goes on through a change of form: the agent's own
    /// program joins the conversation where it is, so nobody is asked to
    /// stop it first, and what it does comes here either way.
    fn keeps(&self) -> bool {
        false
    }
    /// Back from the Terminal: how to read what was said there since the
    /// message with key `after`, as items; it runs on a thread of its own.
    fn reader(&mut self, _after: Option<&str>) -> Box<dyn FnOnce() -> Vec<J> + Send> {
        Box::new(Vec::new)
    }
    /// Whether a message must wait before it goes to the agent: the last
    /// process is not proven gone yet.
    fn blocked(&self) -> bool {
        process::leaving()
    }
    /// A message waits for the agent, which may not start: it asks.
    fn waiting(&mut self) {}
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
    /// The person's answer to an ask, before the card closes: whether the
    /// agent has the words given with it, too. Else they are the person's
    /// next message.
    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String>;
    fn stop(&mut self, hard: bool) -> Result<(), String>;
    fn option(&mut self, id: &str, value: &J) -> Result<(), String>;
    fn act(&mut self, item: &J, action: &str) -> Result<(), String>;
    fn commands(&mut self) -> J {
        J::Arr(Vec::new())
    }
    /// A request of the chat's panels (0.29) that asks the agent itself:
    /// `what` is its `do`. Answered now, or later with `Event::Answer` and
    /// `key`; a driver that cannot says so.
    fn asks(&mut self, _key: &str, _what: &str, _request: &J) -> Result<Option<J>, String> {
        Err(crate::chat::asked::NOT_HERE.into())
    }
    /// compact, clear or form.
    fn control(&mut self, what: &str, request: &J) -> Result<(), String>;
    /// Ends the agent: the program is ending.
    fn end(&mut self) {}
    /// The Terminal was closed, and this program ends at once: what works
    /// for the chat outside it is told to stop. What runs here is ended by
    /// its guard.
    fn closed(&mut self) {}
    /// Whether it follows a conversation that goes on in a Terminal: the
    /// program then keeps nothing, never keeps the computer awake, and
    /// gives way to a chat that starts there.
    fn follows(&self) -> bool {
        false
    }
    /// Whether what a client asks for the conversation with `session` is for
    /// this one: what a Terminal shows may have changed by the time it comes.
    fn serves(&mut self, _session: &str) -> bool {
        true
    }
    /// Whether the program is to end: what it showed is gone.
    fn over(&self) -> bool {
        false
    }
    /// How many clients the program has now.
    fn clients(&mut self, _count: usize) {}
    /// Whether it can go back in its conversation to before a message of
    /// the person's, and begin a copy of the conversation at an answer.
    fn can_go_back(&self) -> bool {
        false
    }
    /// Goes back to before `message`, a message of the person's that
    /// began a turn, whose turn before was `before` (an item id): what
    /// came since is no longer the agent's, and the next message goes on
    /// from there. What the agent had stays its own, for an undo.
    fn go_back(&mut self, _message: &J, _before: Option<&str>) -> Result<(), String> {
        Err("This agent cannot go back in a conversation.".into())
    }
    /// Undoes `go_back` before a message went: `was` holds the head's
    /// `session`, `begun` and `fork` as they were.
    fn undo_back(&mut self, _was: &J) -> Result<(), String> {
        Err("This agent cannot go back in a conversation.".into())
    }
}

/// A mode of the agent's as a choice of the field's one permission control
/// (0.29): in Moonship's words for every agent, by its `kind` ("ask",
/// "edits", "auto" or "full"), with what it means for this agent.
/// A picture a message names, read only where its kind says it is one and
/// it is a file of at most `most` bytes: kind and size are looked at
/// before a byte is read, and no more than that is read.
pub fn picture_bytes(path: &str, kind: &str, most: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    if !kind.starts_with("image/") {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > most {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(most + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= most).then_some(bytes)
}

pub fn access_choice(id: &str, kind: &str, about: &str) -> J {
    let name = match kind {
        "ask" => "Ask First",
        "edits" => "Accept Edits",
        "auto" => "Auto",
        "full" => "Full Access",
        _ => kind,
    };
    J::obj().with("id", id).with("name", name).with("about", about).with("access", kind)
}

/// The agent's mode that plans first and changes nothing, beside them: the
/// switch by the control.
pub fn plan_choice(id: &str, about: &str) -> J {
    J::obj().with("id", id).with("name", "Plan First").with("about", about).with("plan", true)
}

/// The most a picture sent with a message may be, as Claude takes one.
pub const PICTURE_MOST: u64 = 5 << 20;

/// A picture sent with a message, read only once it is known to be a file
/// of its own of at most `PICTURE_MOST`; none where it is no picture or no
/// file here, so that it goes by its path. Larger, it is refused with words
/// before the turn starts.
pub fn picture(path: &str, kind: &str) -> Result<Option<Vec<u8>>, String> {
    use std::io::Read;
    if !kind.starts_with("image/") {
        return Ok(None);
    }
    let Ok(meta) = std::fs::metadata(path) else { return Ok(None) };
    if !meta.is_file() {
        return Ok(None);
    }
    let name = std::path::Path::new(path).file_name().map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
    let large = || format!("The picture {name} is larger than {} MB. Send a smaller one.", PICTURE_MOST >> 20);
    if meta.len() > PICTURE_MOST {
        return Err(large());
    }
    let Ok(file) = std::fs::File::open(path) else { return Ok(None) };
    let mut bytes = Vec::new();
    // What it grew to since is not read past the limit.
    if file.take(PICTURE_MOST + 1).read_to_end(&mut bytes).is_err() {
        return Ok(None);
    }
    if bytes.len() as u64 > PICTURE_MOST {
        return Err(large());
    }
    Ok(Some(bytes))
}
