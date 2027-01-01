//! The saved computers as the map and the phones are told of them
//! (`crate::network`): which computer each is, how its link stands, and in a
//! plain sentence why it is not reached.
use super::{
    pace::Why,
    profile::{self, Host},
    worker::{Paths, Status},
};
use crate::{
    network::{me, picture::Kind, revision},
    update::Version,
};
use std::{fs, io, path::PathBuf, time::SystemTime};

/// Why a computer is not reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Nobody answers there, or not yet.
    Silent,
    /// It answers, and does not let this computer in.
    Refused,
    /// It answers, and has no Moonship.
    Absent,
    /// Another computer answers in its place, or it was set up anew.
    Another,
    /// What is kept of it here cannot be read.
    Unread,
}

impl Trouble {
    /// From what ssh and the Bridge said.
    pub fn read(said: &str) -> Self {
        match Why::read(said) {
            _ if said.contains(super::KEPT) => Self::Unread,
            _ if said.contains("moonship: not found on ") => Self::Absent,
            Why::Away => Self::Silent,
            Why::Refused => Self::Refused,
            Why::Another => Self::Another,
        }
    }

    /// As a sentence for a person who may look at it from a phone: `name` is
    /// that computer's, `here` this one's.
    pub fn says(self, name: &str, here: &str) -> String {
        match self {
            Self::Silent => format!("{name} does not answer."),
            Self::Refused => format!("{name} does not let {here} in any more."),
            Self::Absent => format!("Moonship is not on {name} any more."),
            Self::Another => format!("Another computer answers in the place of {name}, or it was set up anew."),
            Self::Unread => format!("What {here} knows of {name} could not be read."),
        }
    }
}

/// How the link to a computer stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Online,
    /// The first try is under way, or one that a person asked for.
    Making,
    /// It is wanted, and Moonship tries again and again.
    Away(Trouble),
    /// A person disconnected it, or never connected it.
    Off,
}

impl Link {
    fn of(status: Status, wants: impl FnOnce() -> Option<bool>) -> Self {
        match status {
            Status::Online { .. } => Self::Online,
            Status::Connecting => Self::Making,
            Status::Retrying(said) => Self::Away(Trouble::read(&said)),
            Status::Offline(said) => match wants() {
                Some(true) => Self::Away(Trouble::read(&said)),
                Some(false) => Self::Off,
                None => Self::Away(Trouble::Unread),
            },
        }
    }
}

/// A saved computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub name: String,
    /// Its installation of Moonship, as its greeting tells it: 32 hexadecimal
    /// digits. None where it was never reached.
    pub id: Option<String>,
    /// When it was added, as far as its files tell.
    pub added: Option<SystemTime>,
    pub link: Link,
    pub version: Option<Version>,
}

/// All of them, in the order they were added.
pub fn all() -> Result<Vec<Known>, String> {
    let mut known: Vec<Known> = profile::all()?
        .into_iter()
        .map(|(name, host)| match host {
            Ok(host) => one(&host),
            Err(_) => Known { added: profile::added(&name), name, id: None, link: Link::Away(Trouble::Unread), version: None },
        })
        .collect();
    known.sort_by(|a, b| (a.added, &a.name).cmp(&(b.added, &b.name)));
    Ok(known)
}

/// The one saved as `name`: none where there is none.
pub fn named(name: &str) -> Option<Known> {
    all().ok()?.into_iter().find(|known| known.name == name)
}

fn one(host: &Host) -> Known {
    let paths = Paths::for_host(host).ok();
    Known {
        name: host.name.clone(),
        id: peer(host).map(|id| me::hex(&id)),
        added: profile::added(&host.name),
        link: paths.as_ref().map_or(Link::Away(Trouble::Silent), |paths| Link::of(paths.status(), || paths.wants())),
        version: paths.as_ref().and_then(Paths::version),
    }
}

/// Which installation of Moonship answered there the first time.
pub fn peer(host: &Host) -> Option<Vec<u8>> {
    fs::read(host.pin().ok()?).ok().filter(|id| id.len() == 16)
}

/// Where it is kept what a computer said of itself: beside the state of this
/// one, as nobody chose it.
fn file(name: &str) -> Option<PathBuf> {
    let state = crate::restore::path()?;
    profile::named(name).then(|| Some(state.parent()?.join("computers").join(name)))?
}

/// The system of a computer and what kind it is, as it said the last time a
/// link to it was begun (`me::ASKS`).
pub fn about(name: &str) -> Option<(&'static str, Kind)> {
    me::read(&fs::read_to_string(file(name)?).ok()?)
}

/// Keeps what a computer says of itself in that line.
pub fn says(name: &str, line: &str) {
    let Some(told) = me::read(line) else { return };
    if about(name) == Some(told) {
        return;
    }
    let keep = || -> io::Result<()> {
        let file = file(name).ok_or(io::ErrorKind::NotFound)?;
        let folder = file.parent().ok_or(io::ErrorKind::NotFound)?;
        fs::create_dir_all(folder)?;
        let fresh = folder.join(format!(".{name}-{}", std::process::id()));
        fs::write(&fresh, line.trim()).and_then(|()| fs::rename(&fresh, &file)).inspect_err(|_| drop(fs::remove_file(&fresh)))
    };
    // Without it that computer is drawn as any other.
    if keep().is_ok() {
        revision::rises_beside();
    }
}

/// It is no longer saved here.
pub fn forget(name: &str) {
    if let Some(file) = file(name) {
        let _ = fs::remove_file(file);
    }
}

/// Whether two words of a link's state (`Paths::publish`) are two things to a
/// person: that it is tried again and again is one.
pub fn differs(before: &str, now: &str) -> bool {
    let read = |state: &str| {
        let (name, said) = state.split_once(' ').unwrap_or((state, ""));
        match name {
            "online" => Link::Online,
            "connecting" => Link::Making,
            "retrying" => Link::Away(Trouble::read(said)),
            _ => Link::Off,
        }
    };
    read(before) != read(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_that_is_not_reached_says_why_without_a_word_of_ssh() {
        for (said, trouble) in [
            ("ssh: connect to host studio port 22: Operation timed out", Trouble::Silent),
            ("", Trouble::Silent),
            ("SSH ended before the remote Moonship answered. Permission denied (publickey).", Trouble::Refused),
            ("SSH ended before the remote Moonship answered. moonship: not found on Linux x86_64", Trouble::Absent),
            ("REMOTE HOST IDENTIFICATION HAS CHANGED. Host key verification failed.", Trouble::Another),
            ("Moonship device identity changed. Check the remote computer before pairing again", Trouble::Another),
        ] {
            assert_eq!(Trouble::read(said), trouble, "{said}");
            let says = trouble.says("studio", "MacBook Pro");
            assert!(says.contains("studio") && says.ends_with('.') && !["SSH", "ssh", "key", "host"].iter().any(|word| says.contains(word)), "{says}");
        }
    }

    #[test]
    fn a_link_that_is_tried_again_and_again_is_one_thing_to_a_person() {
        let away = "retrying ssh: connect to host studio port 22: Operation timed out";
        assert!(!differs(away, "retrying SSH ended before the remote Moonship answered.") && !differs("online a 1.20 ms", "online a 3.40 ms"));
        assert!(differs("online a 1.20 ms", away) && differs(away, "online a 1.20 ms") && differs("", "connecting") && differs("connecting", "offline"));
        // Until the first try has failed nothing is wrong with it.
        assert!(differs("connecting", away) && differs(away, "connecting"));
        assert!(differs(away, "retrying SSH ended. moonship: not found on Darwin arm64"));
    }
}
