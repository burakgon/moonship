//! A server, from what its maker's page gives to paste.

use super::{Runs, Server, host};
use crate::chat::js::J;

/// A server as a text says it, and what the text leaves open.
#[derive(Clone, Debug, PartialEq)]
pub struct Pasted {
    pub server: Server,
    /// The names of its variables or headers whose value is to be given yet.
    pub missing: Vec<String>,
}

/// What is said of a text that is none of these.
pub const NOT_UNDERSTOOD: &str = "Moonship cannot read this as a command, an address or a server's settings.";

/// The servers `text` says, in its order: an address, a command, or a block
/// of servers' settings. Their names are the text's own, or made of it, and
/// not looked at yet (`Server::check`).
pub fn read(text: &str) -> Result<Vec<Pasted>, String> {
    let text = text.trim();
    let one = |server: Server| Ok(vec![Pasted { missing: server.values.iter().filter(|(_, value)| value.is_empty()).map(|(name, _)| name.clone()).collect(), server }]);
    if host(text).is_some() && !text.contains(char::is_whitespace) {
        return one(Server::new(&name_of_host(text), Runs::Address(text.to_owned())));
    }
    if text.starts_with('{') {
        let block = J::parse(text).ok_or(NOT_UNDERSTOOD)?;
        let servers = block.get("mcpServers").unwrap_or(&block);
        let mut read = Vec::new();
        for (name, server) in servers.members() {
            read.extend(one(of_block(name, server).ok_or(NOT_UNDERSTOOD)?)?);
        }
        return if read.is_empty() { Err(NOT_UNDERSTOOD.into()) } else { Ok(read) };
    }
    let words = crate::settings::words(text).filter(|words| !words.is_empty() && !words[0].starts_with('-')).ok_or(NOT_UNDERSTOOD)?;
    let name = words[0].rsplit('/').next().unwrap_or_default().to_owned();
    one(Server::new(&name, Runs::Command(words)))
}

fn of_block(name: &str, block: &J) -> Option<Server> {
    let words = |key: &str| block.arr(key).iter().map(|word| word.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>();
    let runs = match block.str("url") {
        Some(address) => Runs::Address(address.to_owned()),
        None => Runs::Command(std::iter::once(block.str("command")?.to_owned()).chain(words("args")?).collect()),
    };
    let mut server = Server::new(name, runs);
    let values = block.get(if server.is_address() { "headers" } else { "env" });
    server.values = values.map(J::members).unwrap_or_default().iter().map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned()))).collect::<Option<_>>()?;
    Some(server)
}

/// `mcp.linear.app` as `linear`.
fn name_of_host(address: &str) -> String {
    let host = host(address).unwrap_or_default();
    let host = host.split(':').next().unwrap_or_default();
    let host = ["mcp.", "api.", "www."].iter().find_map(|start| host.strip_prefix(start)).unwrap_or(host);
    host.rsplit_once('.').map_or(host, |(name, _)| name).replace('.', "-")
}
