//! Whose connection a process here serves, by what it is told as it is
//! begun: `bridge serve`, `network phone` and `bridge through`.
//!
//! Moonship Direct has looked at a phone's certificate before it begins one
//! of them, and says which that was; `moonship-link` says the key that whoever
//! came in over the road has shown. sshd says of a connection only where it
//! comes from and by which ports; that tells it from every other one of the
//! same time. So which phone it is stands in a file by that name, as soon as
//! the phone has said so on it (`phone`): whatever else runs on the same
//! connection is then known to be that phone's.

use super::message::is_id;
use crate::road;
use crate::{runtime::Runtime, sys};
use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

/// Told by Moonship Direct alone: the hash of the certificate that it has
/// verified, in 64 hexadecimal digits.
pub const PIN_VAR: &str = "MOONSHIP_PHONE_PIN";

/// What sshd says as `SSH_CONNECTION`, told to a far end that the Core began
/// for the one that sshd began (`bridge::carry`).
pub const FROM_VAR: &str = "MOONSHIP_BRIDGE_CONNECTION";

/// How long a file of a connection stays that nothing was said on since: a
/// phone says who it is again and again on one that goes on.
const STAYS: Duration = Duration::from_secs(7 * 86_400);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connection {
    /// Over Direct, from the phone with this certificate.
    Direct(String),
    /// Over SSH: both addresses and ports, as sshd says them.
    Ssh(String),
    /// Over the road, from the phone or the computer with this key.
    Link(String),
}

/// Whether this is the hash of a certificate as Direct says it.
fn is_pin(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// What sshd says of a connection, where it is that and nothing else.
pub fn ssh(told: &str) -> Option<String> {
    let words: Vec<&str> = told.split_ascii_whitespace().collect();
    let [from, from_port, to, to_port] = words[..] else { return None };
    // An address on one of its own networks names the interface too.
    let address = |word: &str| {
        let (ip, zone) = word.split_once('%').unwrap_or((word, ""));
        ip.parse::<IpAddr>().is_ok() && zone.len() <= 32 && zone.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };
    let port = |word: &str| word.parse::<u16>().is_ok();
    (address(from) && port(from_port) && address(to) && port(to_port)).then(|| words.join(" "))
}

impl Connection {
    /// The one this process serves: none where nobody from elsewhere began it.
    pub fn mine() -> Option<Self> {
        if let Ok(pin) = std::env::var(PIN_VAR) {
            return is_pin(&pin).then_some(Self::Direct(pin));
        }
        if let Ok(key) = std::env::var(road::FROM_VAR) {
            return road::way::is_key(&key).then_some(Self::Link(key));
        }
        [FROM_VAR, "SSH_CONNECTION"].into_iter().find_map(|name| ssh(&std::env::var(name).ok()?)).map(Self::Ssh)
    }

    /// As a line of a file.
    pub fn line(&self) -> String {
        match self {
            Self::Direct(pin) => format!("direct {pin}"),
            Self::Ssh(connection) => format!("ssh {connection}"),
            Self::Link(key) => format!("link {key}"),
        }
    }

    pub fn parse(line: &str) -> Option<Self> {
        match line.trim().split_once(' ')? {
            ("direct", pin) => is_pin(pin).then(|| Self::Direct(pin.to_owned())),
            ("ssh", connection) => ssh(connection).map(Self::Ssh),
            ("link", key) => road::way::is_key(key).then(|| Self::Link(key.to_owned())),
            _ => None,
        }
    }

    fn file(connection: &str) -> PathBuf {
        let name = super::me::hex(&sys::sha256(connection.as_bytes())[..8]);
        Runtime::locate().dir.join(format!("{BEGINS}{name}"))
    }

    /// Phone `id` has said that it is at the other end of this one.
    pub fn is(&self, id: &str) {
        let Self::Ssh(connection) = self else { return };
        let file = Self::file(connection);
        let fresh = file.with_extension(std::process::id().to_string());
        // Without it the phone is one whose name nobody knows until it
        // connects again: no reason to refuse it anything.
        let _ = Runtime::locate().ensure_private().and_then(|()| fs::write(&fresh, id)).and_then(|()| fs::rename(&fresh, &file)).inspect_err(|_| drop(fs::remove_file(&fresh)));
        sweep();
    }

    /// Which phone is at the other end: over SSH as it said, over the road by
    /// its key. None over Direct, which knows it by its certificate.
    pub fn told(&self) -> Option<String> {
        match self {
            Self::Ssh(connection) => fs::read_to_string(Self::file(connection)).ok().filter(|id| is_id(id)),
            Self::Link(key) => super::phones::with_link(key).map(|record| record.id),
            Self::Direct(_) => None,
        }
    }
}

/// How the name of such a file begins.
const BEGINS: &str = "phone-";

/// Takes away the files of connections that are long over.
fn sweep() {
    for entry in fs::read_dir(Runtime::locate().dir).into_iter().flatten().flatten() {
        let old = || entry.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|since| since > STAYS);
        if entry.file_name().to_string_lossy().starts_with(BEGINS) && old() {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_is_what_sshd_or_direct_says_and_nothing_else() {
        let ours = "192.0.2.7 52344 192.0.2.1 22";
        assert_eq!(ssh(ours).as_deref(), Some(ours));
        assert_eq!(ssh("fe80::1%en0 52344 fe80::2%en0 22").as_deref(), Some("fe80::1%en0 52344 fe80::2%en0 22"));
        for other in ["", "192.0.2.7", "192.0.2.7 22", "192.0.2.7 52344 192.0.2.1", "studio 52344 192.0.2.1 22", "192.0.2.7 -1 192.0.2.1 22", "192.0.2.7 52344 192.0.2.1 22 PATH=/tmp", "fe80::1%/../x 1 fe80::2 22"] {
            assert_eq!(ssh(other), None, "{other}");
        }
        for connection in [Connection::Ssh(ours.into()), Connection::Direct("ab".repeat(32)), Connection::Link("cd".repeat(32))] {
            assert_eq!(Connection::parse(&connection.line()), Some(connection));
        }
        for other in ["", "direct", "direct abc", "link abc", "ssh studio", "web 192.0.2.7 52344 192.0.2.1 22"] {
            assert_eq!(Connection::parse(other), None, "{other}");
        }
    }
}
