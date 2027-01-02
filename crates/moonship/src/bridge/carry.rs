//! The far end of a Bridge in the person's own login (ADR-0067). What sshd
//! begins on a Mac is in the background, where the login keychain is locked:
//! `gh`, Git and the agents' own programs find no sign-in there. So the far
//! end that sshd began asks the Core, which is in the login at the screen, to
//! begin one there on their connection, and from then on only carries bytes.
use super::GATES_VAR;
use crate::sys::Waits as _;
use crate::{cli, login, network::connection, road, sys, wire, wire::Request};
use std::fs::File;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// The address a far end of the Core's is told that the connection comes
/// from: what sshd says as `SSH_CONNECTION`, which is not passed on, as the
/// programs it runs would take themselves to be over SSH.
pub(crate) const FROM_VAR: &str = "MOONSHIP_BRIDGE_FROM";

/// How long the Core has to begin one before this end serves by itself, and
/// a far end to leave once its connection ended.
pub(super) const PATIENCE: Duration = Duration::from_secs(5);

/// What the Core begins in the login says these first. A reply of the Core
/// begins with its length, which is never as much as they are.
pub(super) const FIRST: &[u8; 4] = b"MOON";

/// The far end that this computer's Core began for this one: the connection
/// to it, past how its greeting begins. None where this one is itself in a
/// login at the screen, or on Linux; and where the Core is of none, is older
/// or refuses, as it does to a program in a Terminal. Then this one serves.
pub(super) fn begun() -> Option<UnixStream> {
    ask(&Request::FarEnd { told: told() })
}

/// Has the Core begin in the login what `request` asks for, on a connection
/// that is its own from then on: past `FIRST`.
pub(super) fn ask(request: &Request) -> Option<UnixStream> {
    if !login::in_the_background() {
        return None;
    }
    let mut core = cli::local_connection(false).ok()??;
    core.reads_within(Some(PATIENCE)).ok()?;
    core.writes_within(Some(PATIENCE)).ok()?;
    wire::send(&mut core, &request.encode()).ok()?;
    let mut first = [0; 4];
    core.read_exact(&mut first).ok()?;
    if first != *FIRST {
        return None;
    }
    core.reads_within(None).ok()?;
    core.writes_within(None).ok()?;
    Some(core)
}

/// What this end knows of who connects: the gates the sender judges, the
/// address it comes from, and which connection of sshd's or of the road it
/// is.
fn told() -> Vec<String> {
    let gates = std::env::var(GATES_VAR).ok().map(|gates| format!("{GATES_VAR}={gates}"));
    let from = super::incoming::from().map(|from| format!("{FROM_VAR}={from}"));
    let connection = std::env::var("SSH_CONNECTION").ok().and_then(|told| connection::ssh(&told)).map(|told| format!("{}={told}", connection::FROM_VAR));
    let key = std::env::var(road::FROM_VAR).ok().map(|key| format!("{}={key}", road::FROM_VAR));
    gates.into_iter().chain(from).chain(connection).chain(key).collect()
}

/// What the Core passes on of that: these alone, a number, an address, two
/// addresses with their ports, and a key.
pub(crate) fn known(told: &[String]) -> Vec<(&'static str, String)> {
    let value = |name: &str| told.iter().find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='));
    let gates = value(GATES_VAR).and_then(|gates| gates.trim().parse::<u32>().ok()).map(|gates| (GATES_VAR, gates.to_string()));
    let from = value(FROM_VAR).and_then(|from| from.parse::<IpAddr>().ok()).map(|from| (FROM_VAR, from.to_string()));
    let connection = value(connection::FROM_VAR).and_then(connection::ssh).map(|told| (connection::FROM_VAR, told));
    let key = value(road::FROM_VAR).filter(|key| road::way::is_key(key)).map(|key| (road::FROM_VAR, key.to_owned()));
    gates.into_iter().chain(from).chain(connection).chain(key).collect()
}

/// Carries what comes on standard input to `far`, and what it says, behind
/// `first`, to standard output, each as it comes: until either side ends.
/// `far` has as long as `leaves` to say its last, once the input ended and
/// as long as anybody hears it.
pub(super) fn carry(far: UnixStream, first: &[u8], leaves: Duration) -> io::Result<()> {
    let mut input = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let mut output = File::from(io::stdout().as_fd().try_clone_to_owned()?);
    let mut from = far.try_clone()?;
    let heard = output.try_clone()?;
    std::thread::Builder::new().name("carry".into()).spawn(move || {
        let mut far = far;
        let _ = pass(&mut input, &mut far);
        // It hears the end, says its last and leaves, and this with it.
        let _ = far.shutdown(Shutdown::Write);
        let until = Instant::now() + leaves;
        while Instant::now() < until && !sys::unread(heard.as_raw_fd()) {
            std::thread::sleep(Duration::from_millis(200));
        }
        std::process::exit(0);
    })?;
    output.write_all(first)?;
    // An end of either side is how a connection ends, not a fault.
    let _ = pass(&mut from, &mut output);
    Ok(())
}

fn pass(from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
    let mut buffer = vec![0; 64 << 10];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => to.write_all(&buffer[..n])?,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_core_passes_on_a_number_and_an_address_and_nothing_else_it_is_told() {
        let known = |told: &[&str]| known(&told.iter().map(|pair| (*pair).to_owned()).collect::<Vec<_>>());
        assert_eq!(known(&["MOONSHIP_BRIDGE_GATES=2", "MOONSHIP_BRIDGE_FROM=192.0.2.7"]), [(GATES_VAR, "2".to_owned()), (FROM_VAR, "192.0.2.7".to_owned())]);
        assert_eq!(known(&["MOONSHIP_BRIDGE_FROM=2001:db8::7"]), [(FROM_VAR, "2001:db8::7".to_owned())]);
        assert_eq!(known(&["MOONSHIP_BRIDGE_CONNECTION=192.0.2.7 52344 192.0.2.1 22"]), [(connection::FROM_VAR, "192.0.2.7 52344 192.0.2.1 22".to_owned())]);
        assert_eq!(known(&[&format!("MOONSHIP_LINK_FROM={}", "a".repeat(64))]), [(road::FROM_VAR, "a".repeat(64))]);
        // Another name, one that only begins so, and what is neither a number
        // nor an address nor a key: none of it reaches the environment of a far
        // end.
        for other in ["DYLD_INSERT_LIBRARIES=/tmp/x", "MOONSHIP_BRIDGE_GATES_2=2", "MOONSHIP_BRIDGE_GATES", "MOONSHIP_BRIDGE_GATES=", "MOONSHIP_BRIDGE_GATES=0.30", "MOONSHIP_BRIDGE_GATES=2\nPATH=/tmp", "MOONSHIP_BRIDGE_FROM=studio", "MOONSHIP_BRIDGE_FROM=192.0.2.7 PATH=/tmp", "MOONSHIP_BRIDGE_CONNECTION=192.0.2.7", "MOONSHIP_BRIDGE_CONNECTION=192.0.2.7 52344 192.0.2.1 22 PATH=/tmp", "MOONSHIP_LINK_FROM=studio", "MOONSHIP_LINK_PEER=abc.61", "=2", ""] {
            assert_eq!(known(&[other]), [], "{other:?}");
        }
    }

    #[test]
    fn a_reply_of_the_core_is_never_taken_for_the_greeting_of_a_far_end() {
        assert!(u32::from_le_bytes(*FIRST) as usize > wire::MAX_FRAME);
    }
}
