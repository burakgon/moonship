//! `moonship link take CHANNEL`: what `moonship-link` begins for each stream
//! of a phone or a computer that it let in, whose bytes come and go on
//! standard input and output. The other side has shown its key; here it is
//! known by that alone, whatever it says of itself.
//!
//! The channels are those of Moonship Direct, and what is said on each is the
//! same: first one byte, 1 where all is well. What `moonship-link` does by
//! itself, as saying back what measures the way, never comes here.

use super::way::is_key;
use super::{FROM_VAR, computers, helper};
use crate::bridge::{self, GATES, GATES_VAR, PROOF_VAR};
use crate::chat::js::J;
use crate::network::message::{self, NAME, said};
use crate::network::{me, phones, records};
use crate::sys;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TERMINAL: &str = "1";
/// A terminal as well, where the same Moonship is there as before.
const RESUME: &str = "8";
const SERVERS: &str = "9";
const FILES: &str = "11";
const NETWORK: &str = "12";
const THROUGH: &str = "13";
/// The far end of a link, for a computer.
const COMPUTER: &str = "15";
/// The simulators and emulators of this computer.
const DEVICES: &str = "17";

/// How long the other side has to say what comes first.
const SAYS: Duration = Duration::from_secs(20);

const YES: u8 = 1;
const NO: u8 = 0;

/// The stream, with no buffer between: what is not read here is for whoever
/// goes on with it.
struct Ends {
    input: File,
    output: File,
}

pub fn run(channel: &str) -> Result<(), String> {
    let key = std::env::var(FROM_VAR).ok().filter(|key| is_key(key)).ok_or("Moonship begins this by itself, for a phone or a computer that came in.")?;
    let words = |why: io::Error| why.to_string();
    let mut ends = Ends { input: File::from(io::stdin().as_fd().try_clone_to_owned().map_err(words)?), output: File::from(io::stdout().as_fd().try_clone_to_owned().map_err(words)?) };
    let is_phone = phones::with_link(&key).is_some();
    let is_computer = !is_phone && computers::one(&key).is_some();
    let done = match channel {
        TERMINAL if is_phone => ends.says(&[YES]).and_then(|()| moonship(&["bridge", "serve"], &[(GATES_VAR, GATES.to_string())])),
        RESUME if is_phone => ends.hears_proof().and_then(|proof| moonship(&["bridge", "serve"], &[(GATES_VAR, GATES.to_string()), (PROOF_VAR, me::hex(&proof))])),
        NETWORK if is_phone => ends.says(&[YES]).and_then(|()| moonship(&["network", "phone"], &[])),
        THROUGH if is_phone => moonship(&["bridge", "through"], &[]),
        SERVERS if is_phone || is_computer => ends.lists_servers(),
        FILES if is_phone || is_computer => ends.serves_files(),
        DEVICES if is_phone || is_computer => ends.says(&[YES]).and_then(|()| moonship(&["bridge", "devices"], &[])),
        COMPUTER if is_computer => ends.hears_computer(&key).and_then(|gates| moonship(&["bridge", "serve"], &[(GATES_VAR, gates.to_string())])),
        _ => ends.says(&[NO]),
    };
    done.map_err(words)
}

impl Ends {
    fn says(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.output.write_all(bytes)
    }

    /// Reads that many bytes, within the time that anybody has for it.
    fn hears<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let (mut bytes, mut got) = ([0; N], 0);
        self.until_whole(|input| {
            got += input.read(&mut bytes[got..])?;
            Ok(got)
        }, N)?;
        Ok(bytes)
    }

    /// Reads until `more` has as much as is wanted.
    fn until_whole(&mut self, mut more: impl FnMut(&mut File) -> io::Result<usize>, wanted: usize) -> io::Result<()> {
        let (until, mut before) = (Instant::now() + SAYS, 0);
        while before < wanted {
            let mut fds = [sys::PollFd { fd: self.input.as_raw_fd(), events: sys::POLLIN, revents: 0 }];
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if sys::poll(&mut fds, left)? == 0 {
                continue;
            }
            match more(&mut self.input) {
                Ok(now) if now == before => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(now) => before = now,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn message(&mut self) -> io::Result<J> {
        let length = u32::from_be_bytes(self.hears::<4>()?) as usize;
        if length == 0 || length > message::MOST {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let (mut text, mut got) = (vec![0; length], 0);
        self.until_whole(|input| {
            got += input.read(&mut text[got..])?;
            Ok(got)
        }, length)?;
        J::parse(&String::from_utf8_lossy(&text)).ok_or_else(|| io::ErrorKind::InvalidData.into())
    }

    /// The greeting that the phone knows, which the far end's own is to be.
    fn hears_proof(&mut self) -> io::Result<[u8; bridge::HELLO]> {
        self.hears()
    }

    /// A computer says who it is, and hears what this one is. What it judges
    /// of a person's requests is what counts of it from here on.
    fn hears_computer(&mut self, key: &str) -> io::Result<u32> {
        let told = self.message()?;
        let word = |field: &str| said(told.str(field).unwrap_or_default(), NAME);
        // It may have been taken away while it said nothing.
        if computers::one(key).is_none() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        // Without it the computer is no less let in.
        let _ = computers::meets(key, &word("name"), &word("moonship"), records::now());
        let (system, kind) = me::about();
        let here = J::obj().with("name", me::name()).with("moonship", crate::update::Version::current().to_string()).with("system", system).with("kind", kind.word());
        let here = match helper::who() {
            Some(standing) => here.with("link", standing.way.json()),
            None => here,
        };
        let mut answer = vec![YES];
        message::send(&mut answer, &here.text())?;
        self.says(&answer)?;
        Ok(told.num("gates").filter(|gates| *gates >= 0.).map_or(0, |gates| gates as u32))
    }

    fn lists_servers(&mut self) -> io::Result<()> {
        let mut answer = vec![YES];
        message::send(&mut answer, &message::servers(&bridge::servers_here()))?;
        self.says(&answer)
    }

    /// The system's own server of files, as `ssh -s sftp` has it, with what it
    /// may do named one by one.
    fn serves_files(&mut self) -> io::Result<()> {
        const MAY: &str = "open,close,read,write,lstat,fstat,fsetstat,opendir,readdir,remove,mkdir,realpath,stat,rename,posix-rename,fsync";
        let Some(server) = files_server() else { return self.says(&[NO]) };
        self.says(&[YES])?;
        let mut command = Command::new(server);
        command.args(["-u", "077", "-p", MAY]).env_clear().env("PATH", "/usr/bin:/bin").env("LANG", "en_US.UTF-8");
        if let Some(home) = std::env::var_os("HOME") {
            command.env("HOME", &home).current_dir(home);
        }
        Err(command.exec())
    }
}

/// Goes on as another command of Moonship's, in the person's home, as one that
/// sshd begins.
fn moonship(words: &[&str], told: &[(&str, String)]) -> io::Result<()> {
    let mut command = Command::new(crate::beside::own()?);
    command.args(words);
    for name in ["MOONSHIP_TERMINAL", "SSH_CONNECTION", GATES_VAR, PROOF_VAR, super::PEER_VAR, crate::network::connection::PIN_VAR, crate::network::connection::FROM_VAR] {
        command.env_remove(name);
    }
    command.envs(told.iter().map(|(name, value)| (name, value)));
    if let Some(home) = std::env::var_os("HOME") {
        command.current_dir(home);
    }
    Err(command.exec())
}

/// Where the systems keep it, which differs from one Linux to the next; else
/// where this one's sshd says that it is.
fn files_server() -> Option<String> {
    const PLACES: [&str; 6] = ["/usr/libexec/sftp-server", "/usr/lib/openssh/sftp-server", "/usr/libexec/openssh/sftp-server", "/usr/lib/ssh/sftp-server", "/usr/lib/misc/sftp-server", "/usr/lib/sftp-server"];
    let there = |place: &str| sys::executable(Path::new(place));
    let found = PLACES.into_iter().find(|place| there(place)).map(str::to_owned);
    found.or_else(|| told_by_sshd(&std::fs::read_to_string("/etc/ssh/sshd_config").ok()?).filter(|place| there(place)))
}

/// `Subsystem sftp /path/to/sftp-server -f AUTHPRIV`.
fn told_by_sshd(config: &str) -> Option<String> {
    config.lines().find_map(|line| {
        let mut words = line.split_ascii_whitespace();
        let is = words.next()?.eq_ignore_ascii_case("subsystem") && words.next()? == "sftp";
        words.next().filter(|place| is && place.starts_with('/')).map(str::to_owned)
    })
}

/// Asks a shell of this computer, as `through` asks the one of another.
pub fn shell(asks: &str, most: u64) -> Option<String> {
    let mut shell = Command::new("/bin/sh").args(["-c", asks]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut said = Vec::new();
    let read = shell.stdout.take().map(|out| out.take(most).read_to_end(&mut said));
    let _ = shell.wait();
    read?.ok()?;
    Some(String::from_utf8_lossy(&said).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_of_files_is_where_sshd_says_that_it_is() {
        assert_eq!(told_by_sshd("Port 22\n# Subsystem sftp /no\nSubsystem\tsftp\t/opt/ssh/sftp-server -f AUTHPRIV\n").as_deref(), Some("/opt/ssh/sftp-server"));
        assert_eq!(told_by_sshd("Subsystem sftp internal-sftp\n"), None);
        assert_eq!(told_by_sshd(""), None);
    }

    /// What it reads is what it was asked for: the rest is for the program
    /// that goes on.
    #[test]
    fn what_comes_behind_the_first_words_is_left_where_it_is() {
        let (ours, theirs) = std::os::unix::net::UnixStream::pair().unwrap();
        let mut sent = Vec::new();
        message::send(&mut sent, r#"{"name":"studio","gates":5}"#).unwrap();
        (&theirs).write_all(&[&sent[..], b"behind"].concat()).unwrap();
        let file = |stream: &std::os::unix::net::UnixStream| File::from(std::os::fd::OwnedFd::from(stream.try_clone().unwrap()));
        let mut ends = Ends { input: file(&ours), output: file(&ours) };
        let told = ends.message().unwrap();
        assert_eq!((told.str("name"), told.num("gates")), (Some("studio"), Some(5.)));
        assert_eq!(&ends.hears::<6>().unwrap(), b"behind");
        drop(theirs);
        assert!(ends.hears::<1>().is_err());
    }
}
