//! A server, from what its maker's page gives to paste.

use super::{Runs, Server, host, own};
use crate::chat::js::J;

/// A server as a text says it, and what the text leaves open.
#[derive(Clone, Debug, PartialEq)]
pub struct Pasted {
    pub server: Server,
    /// The names of its variables or headers whose value is to be given yet.
    pub missing: Vec<String>,
    /// What of it the list cannot keep, in the words of `told::Found`; empty
    /// where it keeps all of it.
    pub cannot: String,
}

impl Pasted {
    /// Why it cannot go into the list as the text has it.
    pub fn objection(&self) -> Option<String> {
        (!self.cannot.is_empty()).then(|| format!("Moonship cannot keep all of it: {}.", self.cannot))
    }
}

/// What is said of a text that is none of these.
pub const NOT_UNDERSTOOD: &str = "Moonship cannot read this as a command, an address or a server's settings.";

/// The servers `text` says, in its order: an address, a command, or a block
/// of servers' settings. Their names are the text's own, or made of it, and
/// not looked at yet (`Server::check`).
pub fn read(text: &str) -> Result<Vec<Pasted>, String> {
    let text = text.trim();
    let pasted = |server: Server, cannot: &str| Pasted { missing: server.values.iter().filter(|(_, value)| value.is_empty()).map(|(name, _)| name.clone()).collect(), server, cannot: cannot.into() };
    let one = |server: Server| Ok(vec![pasted(server, "")]);
    if host(text).is_some() && !text.contains(char::is_whitespace) {
        return one(Server::new(&name_of_host(text), Runs::Address(text.to_owned())));
    }
    if text.starts_with('{') {
        let block = J::parse(text).ok_or(NOT_UNDERSTOOD)?;
        let servers = block.get("mcpServers").unwrap_or(&block);
        let mut read = Vec::new();
        for (name, entry) in servers.members() {
            let theirs = own::theirs(name, entry);
            read.push(pasted(theirs.server.ok_or(NOT_UNDERSTOOD)?, theirs.cannot));
        }
        return if read.is_empty() { Err(NOT_UNDERSTOOD.into()) } else { Ok(read) };
    }
    let words = crate::settings::words(text).filter(|words| !words.is_empty() && !words[0].starts_with('-')).ok_or(NOT_UNDERSTOOD)?;
    let name = words[0].rsplit('/').next().unwrap_or_default().to_owned();
    one(Server::new(&name, Runs::Command(words)))
}

/// `mcp.linear.app` as `linear`.
fn name_of_host(address: &str) -> String {
    let host = host(address).unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    let host = ["mcp.", "api.", "www."].iter().find_map(|start| host.strip_prefix(start)).unwrap_or(host);
    host.rsplit_once('.').map_or(host, |(name, _)| name).replace('.', "-")
}
