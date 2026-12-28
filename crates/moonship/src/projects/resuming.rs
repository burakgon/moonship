//! The conversations agents keep on this computer, listed and resumed:
//! read here, where their files are, outside the Core, which tells only
//! which of its Terminals hold which and opens the one that resumes one.
use super::exchange;
use crate::chat::js::J;
use crate::conversations;
use std::os::unix::net::UnixStream;
use std::path::Path;

/// `projects conversations`: every agent's here, newest first, each one
/// open in a Terminal here with that Terminal.
pub(super) fn list(mut stream: UnixStream) -> Result<String, String> {
    let (held, others) = held(&mut stream)?;
    let (all, unread) = conversations::list(&others);
    let chats: Vec<&str> = crate::chat::agents().into_iter().filter(|agent| crate::chat::resumes_as_chat(agent)).collect();
    let told: Vec<String> = all.iter().map(|c| c.json(chats.contains(&c.agent), terminal_of(&held, c.agent, &c.id))).collect();
    Ok(format!(r#"{{"version":1,"conversations":[{}],"agents":{}}}"#, told.join(","), conversations::looked_through(&others, unread).text()))
}

/// `projects conversations --with WORDS [--in FOLDER]… [--from N]`: those
/// whose messages have the words, newest first, each with the messages
/// that have them; read for a few seconds once they are listed, from the
/// `N`th, and told with how far it read of how many, at least one further,
/// so that the asker asks on from there; and with whose conversations it
/// read.
pub(super) fn with_words(mut stream: UnixStream, args: &[&str]) -> Result<String, String> {
    const USE: &str = "Use projects conversations --with WORDS [--in FOLDER]... [--from N].";
    let [words, rest @ ..] = args else { return Err(USE.into()) };
    if words.trim().is_empty() || words.len() > 1000 || words.chars().any(char::is_control) {
        return Err("Type the words to find on one line, up to 1,000 characters.".into());
    }
    let (mut folders, mut from) = (Vec::new(), 0);
    for pair in rest.chunks(2) {
        match pair {
            ["--in", folder] if folder.starts_with('/') && folders.len() < 64 => folders.push((*folder).to_owned()),
            ["--from", n] => from = n.parse().map_err(|_| USE.to_owned())?,
            _ => return Err(USE.into()),
        }
    }
    let (held, others) = held(&mut stream)?;
    let chats: Vec<&str> = crate::chat::agents().into_iter().filter(|agent| crate::chat::resumes_as_chat(agent)).collect();
    let words = conversations::said::Words::of(words);
    let searched = conversations::said::search(&others, &words, &folders, from, std::time::Duration::from_millis(2500));
    let told: Vec<String> = searched.found.iter().map(|(c, hits)| conversations::said::json(c, chats.contains(&c.agent), terminal_of(&held, c.agent, &c.id), hits)).collect();
    let agents = conversations::looked_through(&others, searched.unread);
    Ok(format!(r#"{{"version":1,"read":{},"of":{},"conversations":[{}],"agents":{}}}"#, searched.read, searched.of, told.join(","), agents.text()))
}

/// `projects conversation AGENT ID|TERMINAL`: a look at one before it goes on,
/// or at the one a Terminal here holds: which it is, its first message and the
/// last ones, the files changed in it, since when it goes, how much was said,
/// the file its agent keeps it in, and the command that resumes it in any
/// terminal of this computer.
pub(super) fn look(mut stream: UnixStream, which: &[&str]) -> Result<String, String> {
    let (held, others) = held(&mut stream)?;
    let found = match which {
        [agent, id] if conversations::can_be(agent, id) => {
            let now = conversations::moved::now(agent, id);
            conversations::find(agent, now.as_deref().unwrap_or(id), &others).ok_or(conversations::GONE)?
        }
        [terminal] => {
            let terminal: u32 = terminal.parse().map_err(|_| "Give the number of a Terminal, or an agent and the id of one of its conversations.")?;
            of_terminal(&held, terminal, &others)?
        }
        _ => return Err(NAME_ONE.into()),
    };
    Ok(conversations::look::look(&found).json(&found, &others))
}

/// `projects conversation-read AGENT:SESSION`: what was said in one, for another
/// computer (`chat::by_name`).
pub(super) fn read(mut stream: UnixStream, args: &[&str]) -> Result<String, String> {
    let (held, others) = held(&mut stream)?;
    crate::chat::by_name::answer(args, &Here { held, others })
}

/// The conversation Terminal `terminal` holds, as its agent keeps it, or as the
/// journal of its chat has it where that agent's own records are not read.
fn of_terminal(held: &[Held], terminal: u32, others: &[conversations::Elsewhere]) -> Result<conversations::Conversation, String> {
    let mine: Vec<&Held> = held.iter().filter(|held| held.terminal == terminal).collect();
    let agent = mine.iter().find(|held| !held.agent.is_empty()).ok_or_else(|| if mine.is_empty() { format!("Terminal {terminal} holds no conversation.") } else { NOTHING_SAID.into() })?.agent.as_str();
    let find = |held: &&&Held| conversations::find(agent, &held.id, others);
    mine.iter().find_map(|held| find(&held)).ok_or_else(|| NOTHING_SAID.into())
}

/// Why one that is open has nothing to be told of: its agent keeps it once
/// something was said.
const NOTHING_SAID: &str = "Nothing was said in this conversation yet.";

/// `projects conversation-delete AGENT ID`: deletes one for good, which only a
/// person does: not one that is open here, nor one that runs elsewhere. What is
/// of it alone goes to the Trash of this computer.
pub(super) fn delete(mut stream: UnixStream, agent: &str, id: &str) -> Result<String, String> {
    if !conversations::can_be(agent, id) {
        return Err(NAME_ONE.into());
    }
    super::granted_here(&stream, false, "conversation-access")?;
    let now = conversations::moved::now(agent, id);
    let id = now.as_deref().unwrap_or(id);
    let (held, others) = held(&mut stream)?;
    let found = conversations::find(agent, id, &others).ok_or(conversations::GONE)?;
    if there(&held, agent, id).is_some() {
        return Err(conversations::deleting::OPEN.into());
    }
    if found.running {
        return Err(conversations::deleting::RUNNING.into());
    }
    let left = conversations::deleting::delete(&found, &others, crate::review::files::throw_away)?;
    let left: Vec<J> = left.iter().map(|path| J::from(&path.to_string_lossy().into_owned())).collect();
    let told = J::obj().with("version", 1u64).with("deleted", found.title.as_str());
    Ok(if left.is_empty() { told } else { told.with("left", J::Arr(left)) }.text())
}

/// What is said of an agent whose conversations are not kept here, or of an
/// id that is none.
const NAME_ONE: &str = "Name claude, codex, pi, opencode or antigravity, and the id of one of its conversations.";

/// `projects resume AGENT ID [chat [asleep]]`: the Terminal that has it, if
/// one has it already, or a new one that resumes it, in its own folder. A
/// chat known from its journal alone opens again as that chat, to be read
/// also where its agent is not here any more. An agent that sleeps in it is
/// woken in its Terminal, unless who asks leaves it `asleep`, as a task does.
/// Nothing the caller says of it is taken but which it is: all else is
/// looked up again, now.
pub(super) fn resume(mut stream: UnixStream, agent: &str, id: &str, chat: bool, wakes: bool) -> Result<String, String> {
    if !conversations::can_be(agent, id) {
        return Err(NAME_ONE.into());
    }
    // One that went on in another folder as a copy is that copy.
    let now = conversations::moved::now(agent, id);
    let id = now.as_deref().unwrap_or(id);
    let (held, others) = held(&mut stream)?;
    let found = conversations::find(agent, id, &others).ok_or(conversations::GONE)?;
    if let Some(there) = there(&held, agent, id) {
        let terminal = there.terminal;
        if there.asleep && wakes {
            exchange(&mut stream, false, &["wake-now", &terminal.to_string()])?;
        }
        return Ok(format!(r#"{{"version":1,"terminal":{terminal},"open":true}}"#));
    }
    if !Path::new(&found.folder).is_dir() {
        return Err(conversations::gone(&found.folder));
    }
    if found.running {
        return Err(conversations::RUNNING.into());
    }
    // Kept in a profile's own folder, it goes on through that profile.
    let through = if found.profile.is_empty() { Vec::new() } else { vec!["through", found.profile.as_str()] };
    if found.only_here() {
        let args = [&["resumed", agent, id, &found.folder, "journal"], &through[..]].concat();
        return exchange(&mut stream, false, &args).map_err(|reason| if reason == super::UNKNOWN { OLDER.into() } else { reason });
    }
    if !conversations::installed(agent) {
        return Err(conversations::not_installed(agent));
    }
    if chat && !crate::chat::resumes_as_chat(agent) {
        return Err(conversations::not_as_chat(agent));
    }
    if chat && !crate::chat::agents().contains(&agent) {
        return Err(crate::chat::refused(agent));
    }
    let mut args = vec!["resumed", agent, id, &found.folder];
    args.extend(chat.then_some("chat"));
    args.extend(through);
    exchange(&mut stream, false, &args)
}

/// Why a chat known from its journal is not opened where the Core that runs
/// is of a version before that.
const OLDER: &str = "Update Moonship on the computer this chat was had on to open it again.";

/// A Terminal, the agent in it and the conversation it holds: of a chat,
/// also the chat itself, for any agent.
#[derive(Debug, PartialEq)]
struct Held {
    terminal: u32,
    agent: String,
    id: String,
    /// It sleeps, and has its conversation still: opened a second time, two
    /// programs would write in it once it wakes.
    asleep: bool,
}

/// The folders the profiles of this computer have their agents keep their
/// conversations in, as the Core knows them.
pub(super) fn homes(stream: &mut UnixStream) -> Result<Vec<conversations::Elsewhere>, String> {
    held(stream).map(|(_, others)| others)
}

/// Which conversation each Terminal here holds, with its agent: in an
/// agent's own program, as its programs told, also while that sleeps, or in a
/// chat, as the chat's file says. And the folders the profiles of this
/// computer have their agents keep their own in, as the Core reads them.
fn held(stream: &mut UnixStream) -> Result<(Vec<Held>, Vec<conversations::Elsewhere>), String> {
    let text = exchange(stream, false, &["holding"])?;
    let told = J::parse(&text).ok_or(super::UPDATE)?;
    let terminal = |item: &J| item.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32);
    let mut held = Vec::new();
    for item in told.arr("held") {
        if let (Some(terminal), Some(agent), Some(id)) = (terminal(item), item.str("agent"), item.str("id")) {
            held.push(Held { terminal, agent: agent.to_owned(), id: id.to_owned(), asleep: item.flag("asleep") });
        }
    }
    for item in told.arr("chats") {
        let Some(chat) = item.str("chat").filter(|chat| crate::chat::journal::valid(chat)) else { continue };
        let Some(terminal) = terminal(item) else { continue };
        held.push(Held { terminal, agent: String::new(), id: chat.to_owned(), asleep: false });
        held.extend(crate::chat::journal::session(chat).map(|(agent, id)| Held { terminal, agent, id, asleep: false }));
    }
    let folder = |item: &J| item.str("home").map(Path::new).filter(|folder| folder.is_absolute()).map(Path::to_owned);
    let others = told.arr("homes").iter().filter_map(|item| Some(conversations::Elsewhere { profile: item.str("profile")?.to_owned(), agent: item.str("agent")?.to_owned(), folder: folder(item)? }));
    Ok((held, others.collect()))
}

/// The same for the program of a chat, which asks the Core beside it: nothing
/// is known where that does not answer.
#[derive(Debug, Default)]
pub(crate) struct Here {
    held: Vec<Held>,
    pub(crate) others: Vec<conversations::Elsewhere>,
}

impl Here {
    pub(crate) fn look() -> Here {
        super::turning::with_core(held).map(|(held, others)| Here { held, others }).unwrap_or_default()
    }

    /// The Terminal that has the conversation `id` of `agent`, or the chat of
    /// that id.
    pub(crate) fn terminal(&self, agent: &str, id: &str) -> Option<u32> {
        terminal_of(&self.held, agent, id)
    }

    /// The conversations of `agent` that Terminals here have, whose names begin
    /// so.
    pub(crate) fn beginning<'a>(&'a self, agent: &'a str, begins: &'a str) -> impl Iterator<Item = &'a str> {
        self.held.iter().filter(move |held| held.agent == agent && held.id.starts_with(begins)).map(|held| held.id.as_str())
    }

    #[cfg(test)]
    pub(crate) fn of(held: &[(u32, &str, &str)]) -> Here {
        let held = held.iter().map(|(terminal, agent, id)| Held { terminal: *terminal, agent: (*agent).to_owned(), id: (*id).to_owned(), asleep: false });
        Here { held: held.collect(), others: Vec::new() }
    }
}

fn there<'a>(held: &'a [Held], agent: &str, id: &str) -> Option<&'a Held> {
    held.iter().find(|held| held.id == id && (held.agent == agent || held.agent.is_empty()))
}

fn terminal_of(held: &[Held], agent: &str, id: &str) -> Option<u32> {
    there(held, agent, id).map(|held| held.terminal)
}
