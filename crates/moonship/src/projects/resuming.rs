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
    let all = conversations::list(&others);
    let chats: Vec<&str> = crate::chat::agents().into_iter().filter(|agent| crate::chat::resumes_as_chat(agent)).collect();
    let told: Vec<String> = all.iter().map(|c| c.json(chats.contains(&c.agent), terminal_of(&held, c.agent, &c.id))).collect();
    Ok(format!(r#"{{"version":1,"conversations":[{}]}}"#, told.join(",")))
}

/// `projects conversations --with WORDS [--in FOLDER]… [--from N]`: those
/// whose messages have the words, newest first, each with the messages
/// that have them; read for a few seconds at most, from the `N`th, and told
/// with how far it read of how many, so that the asker asks on from there.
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
    let until = std::time::Instant::now() + std::time::Duration::from_millis(2500);
    let words = conversations::said::Words::of(words);
    let searched = conversations::said::search(&others, &words, &folders, from, until);
    let told: Vec<String> = searched.found.iter().map(|(c, hits)| conversations::said::json(c, chats.contains(&c.agent), terminal_of(&held, c.agent, &c.id), hits)).collect();
    Ok(format!(r#"{{"version":1,"read":{},"of":{},"conversations":[{}]}}"#, searched.read, searched.of, told.join(",")))
}

/// `projects resume AGENT ID [chat]`: the Terminal that has it, if one
/// has it already, or a new one that resumes it, in its own folder.
/// Nothing the caller says of it is taken but which it is: all else is
/// looked up again, now.
pub(super) fn resume(mut stream: UnixStream, agent: &str, id: &str, chat: bool) -> Result<String, String> {
    if conversations::title(agent).is_empty() {
        return Err("Name claude, codex, pi, opencode or antigravity, and the id of one of its conversations.".into());
    }
    let (held, others) = held(&mut stream)?;
    let found = conversations::find(agent, id, &others).ok_or(conversations::GONE)?;
    if let Some(terminal) = terminal_of(&held, agent, id) {
        return Ok(format!(r#"{{"version":1,"terminal":{terminal},"open":true}}"#));
    }
    if !Path::new(&found.folder).is_dir() {
        return Err(conversations::gone(&found.folder));
    }
    if found.running {
        return Err(conversations::RUNNING.into());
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
    // Kept in a profile's own folder, it goes on through that profile.
    if !found.profile.is_empty() {
        args.extend(["through", &found.profile]);
    }
    exchange(&mut stream, false, &args)
}

/// A Terminal, the agent in it and the conversation it holds.
type Held = Vec<(u32, String, String)>;

/// Which conversation each Terminal here holds, with its agent: in an
/// agent's own program, as its programs told, or in a chat, as the chat's
/// file says. And the folders the profiles of this computer have their
/// agents keep their own in, as the Core reads them.
/// The folders the profiles of this computer have their agents keep their
/// conversations in, as the Core knows them.
pub(super) fn homes(stream: &mut UnixStream) -> Result<Vec<conversations::Elsewhere>, String> {
    held(stream).map(|(_, others)| others)
}

fn held(stream: &mut UnixStream) -> Result<(Held, Vec<conversations::Elsewhere>), String> {
    let text = exchange(stream, false, &["holding"])?;
    let told = J::parse(&text).ok_or(super::UPDATE)?;
    let terminal = |item: &J| item.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32);
    let mut held = Vec::new();
    for item in told.arr("held") {
        if let (Some(terminal), Some(agent), Some(id)) = (terminal(item), item.str("agent"), item.str("id")) {
            held.push((terminal, agent.to_owned(), id.to_owned()));
        }
    }
    for item in told.arr("chats") {
        let Some(chat) = item.str("chat").filter(|chat| crate::chat::journal::valid(chat)) else { continue };
        if let (Some(terminal), Some((agent, id))) = (terminal(item), crate::chat::journal::session(chat)) {
            held.push((terminal, agent, id));
        }
    }
    let folder = |item: &J| item.str("home").map(Path::new).filter(|folder| folder.is_absolute()).map(Path::to_owned);
    let others = told.arr("homes").iter().filter_map(|item| Some(conversations::Elsewhere { profile: item.str("profile")?.to_owned(), agent: item.str("agent")?.to_owned(), folder: folder(item)? }));
    Ok((held, others.collect()))
}

fn terminal_of(held: &[(u32, String, String)], agent: &str, id: &str) -> Option<u32> {
    held.iter().find(|(_, a, i)| a == agent && i == id).map(|(terminal, ..)| *terminal)
}
