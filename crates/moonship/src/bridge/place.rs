//! Puts Moonship on another computer, over the SSH that reaches it: where
//! there is none, the one program it needs, for that account alone, in
//! ~/.local. A Moonship that was installed there as a package
//! updates itself from its own signed releases. Nothing is ever put
//! anywhere without a person asking for it, never over a newer one, and never
//! over a launcher that a person wrote. What is sent there puts itself in its
//! place ([`update::place_here`]): it has that alone meanwhile, and looks again
//! what stands there by then.
use super::{profile::Host, worker};
use crate::{
    download::{Ended, QUIET, Wanted},
    update::{self, Version},
};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::Child,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// The programs this version can put on another computer, each with its size
/// and SHA-256, as tools/servers.sh lists them. A release builds them and this
/// program beside each other, so no list is there yet when this is compiled:
/// tools/stamp.py writes it into this room of the finished file, before the
/// release is signed as a whole, so that they need no signature of their own.
/// Of any other build the room is empty.
static PROGRAMS: [u8; 1024] = room();
/// Tells the room from everything else in the file, where it stands once.
const MARK: &[u8] = b"the programs for other computers:\n";

const fn room() -> [u8; 1024] {
    let mut room = [0; 1024];
    let mut at = 0;
    while at < MARK.len() {
        room[at] = MARK[at];
        at += 1;
    }
    room
}

/// The list in this program, once a release has written one into it.
fn listed() -> Option<String> {
    let room = crate::sys::written_later(&PROGRAMS);
    let list = room[MARK.len()..].split(|byte| *byte == 0).next()?;
    (!list.is_empty()).then(|| String::from_utf8_lossy(list).into_owned())
}
const RELEASES: &str = "https://github.com/burakgon/moonship/releases/download";
/// Longer than this says nothing, the other side is not working.
const SILENT: Duration = Duration::from_secs(60);
/// A package there fetches some hundred megabytes by itself and says nothing
/// meanwhile, however long it takes: ssh ends where the connection does.
const PACKAGE: Duration = Duration::MAX;

/// How many computers are brought up to date at once: the others wait for
/// one of them to be through.
const AT_ONCE: usize = 4;

/// What goes on, for whoever waits: how far it is, in percent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// As many as go at once go already.
    Waiting,
    Looking,
    Fetching(u8),
    Sending(u8),
    /// The package there does it by itself, since then.
    Updating(Instant),
    Connecting,
}

/// What is on the other computer.
#[derive(Debug, PartialEq, Eq)]
struct Found {
    system: String,
    version: Option<Version>,
    /// Where it is, and how it came there.
    at: String,
    kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Put there by this file, or by hand: one program.
    Alone,
    /// The Mac's app, or the Linux package with its window and browser.
    Package,
    /// Somewhere else: whoever put it there updates it.
    System,
}

/// Only these words are in a command, and no quote: it is read by the
/// account's own shell first, which may be fish or csh. SSH itself, a
/// banner or a shell's start-up file can say something before it.
const LOOK: &str = r#"echo "system $(uname -sm)"; for p in /Applications/Moonship.app/Contents/MacOS/moonship "$HOME/.local/bin/moonship" /usr/local/bin/moonship /usr/bin/moonship; do if test -x "$p"; then echo "at $p"; if test -L "$p"; then echo "to $(readlink "$p")"; else case $(head -c 4 "$p" | od -An -tx1 | tr -d " ") in 7f454c46*|cffaedfe*|cafebabe*) ;; *) echo script ;; esac; fi; "$p" --version; break; fi; done; b="$HOME/.local/lib/moonship"; if test -s "$b/bin/moonship"; then echo ours; fi; if test -e "$b/client.txt" || test -e "$b/share" || test -e "$b/lib"; then echo package; fi"#;

/// A package knows its own releases.
const UPDATE: &str = r#"for p in /Applications/Moonship.app/Contents/MacOS/moonship "$HOME/.local/bin/moonship"; do if test -x "$p"; then exec "$p" update; fi; done; exit 1"#;

/// Where the program there is as new, and the Core that runs is not: it is
/// asked once more to go on as it.
const TAKE: &str = r#"for p in /Applications/Moonship.app/Contents/MacOS/moonship "$HOME/.local/bin/moonship" /usr/local/bin/moonship /usr/bin/moonship; do if test -x "$p" && test -s "$p"; then exec "$p" update --place; fi; done; exit 1"#;

/// It is whole and runs before it puts itself in the place of what is there.
/// Never over a package, whatever was found before.
const PUT: &str = r#"umask 022; b="$HOME/.local/lib/moonship"; if test -e "$b/client.txt" || test -e "$b/share" || test -e "$b/lib"; then echo package; exit 1; fi; echo writing; mkdir -p "$b/bin" "$HOME/.local/bin" || exit 1; t="$b/bin/new.$$"; clean() { rm -f "$t"; }; trap clean EXIT; trap "exit 1" HUP INT TERM; gzip -dc > "$t" || exit 1; chmod 755 "$t" || exit 1; echo running; "$t" --version || exit 1; echo placing; "$t" update --place "$t""#;

impl Found {
    fn read(said: &str) -> Result<Found, String> {
        let mut lines = said.lines().map(str::trim);
        let system = lines.find_map(|line| line.strip_prefix("system ")).ok_or("It did not say what system it runs.")?.to_owned();
        let mut found = Found { system, version: None, at: String::new(), kind: Kind::Alone };
        let (mut own, mut ours) = (false, false);
        for line in lines {
            if let Some(at) = line.strip_prefix("at ") {
                found.at = at.to_owned();
                found.kind = match at {
                    _ if at.starts_with("/Applications/") => Kind::Package,
                    _ if at.ends_with("/.local/bin/moonship") => Kind::Alone,
                    _ => Kind::System,
                };
            } else if let Some(to) = line.strip_prefix("to ") {
                // Somebody's own build, as a link in their folder.
                if found.kind == Kind::Alone && !to.ends_with("/.local/lib/moonship/bin/moonship") {
                    (found.at, found.kind) = (to.to_owned(), Kind::System);
                }
            } else if line == "script" {
                own = true;
            } else if line == "ours" {
                ours = true;
            } else if let Some(version) = line.strip_prefix("Moonship ") {
                found.version = Version::parse(version);
            } else if line == "package" && found.kind == Kind::Alone {
                found.kind = Kind::Package;
            }
        }
        // What a person wrote to begin theirs: it stays, and so does what it
        // leads to, unless that is ours.
        if own && !ours && found.kind == Kind::Alone {
            found.kind = Kind::System;
        }
        Ok(found)
    }
}

/// The name of the program for a system, as `uname -sm` tells it.
fn program(system: &str, host: &str) -> Result<&'static str, String> {
    match system.split_once(' ') {
        Some(("Linux", "x86_64" | "amd64")) => Ok("linux-x86_64"),
        Some(("Linux", "aarch64" | "arm64")) => Ok("linux-aarch64"),
        Some(("Darwin", "arm64")) => Ok("macos-arm64"),
        Some(("Darwin", _)) => Err(format!("Moonship runs on Macs with Apple silicon. {host} has an Intel processor.")),
        _ => Err(format!("Moonship runs on Linux and macOS, on Intel, AMD and Arm processors. {host} has {system}.")),
    }
}

/// For a computer that answered and has no Moonship: whether it can be put
/// there, or why not. `reason` is why connecting failed.
pub fn absent(reason: &str, host: &str) -> Option<Result<(), String>> {
    let (_, system) = reason.split_once("moonship: not found on ")?;
    Some(program(system.trim().trim_end_matches('.'), host).map(drop))
}

/// How large the program called `name` is, packed, and its SHA-256, as a list
/// of them says.
pub fn listed_as(list: &str, name: &str) -> Option<(u64, String)> {
    list.lines().find_map(|line| {
        let mut words = line.split(' ');
        (words.next()? == name).then_some(())?;
        Some((words.next()?.parse::<u64>().ok().filter(|size| (1..64 << 20).contains(size))?, words.next()?.to_owned()))
    })
}

struct Servers {
    list: String,
    /// Of a build that is nobody's release: they are in this folder.
    beside: Option<PathBuf>,
}

impl Servers {
    fn find() -> Result<Servers, String> {
        if let Some(list) = listed() {
            return Ok(Servers { list, beside: None });
        }
        let folder = std::env::var_os("MOONSHIP_SERVERS").map(PathBuf::from).ok_or("This build of Moonship cannot put itself on another computer.")?;
        let list = fs::read_to_string(folder.join("servers.txt")).map_err(|e| format!("no servers.txt: {e}"))?;
        Ok(Servers { list, beside: Some(folder) })
    }

    /// The program for a system: its file, and that it is the very one.
    fn get(&self, name: &str, stop: &AtomicBool, tell: &impl Fn(Step)) -> Result<PathBuf, String> {
        let (size, digest) = listed_as(&self.list, name).ok_or("This version of Moonship has no program for that system.")?;
        let file = format!("moonship-server-{name}.gz");
        let whole = |path: &Path| fs::read(path).is_ok_and(|bytes| bytes.len() as u64 == size && hex(&crate::sys::sha256(&bytes)) == digest);
        if let Some(folder) = &self.beside {
            let path = folder.join(file);
            return if whole(&path) { Ok(path) } else { Err("The program to put there is damaged.".into()) };
        }
        let folder = update::cache().parent().ok_or("no cache folder")?.join("servers");
        let version = folder.join(version!());
        let path = version.join(&file);
        if whole(&path) {
            return Ok(path);
        }
        // Those of other versions are of no more use.
        for other in fs::read_dir(&folder).into_iter().flatten().flatten().filter(|other| other.file_name() != version!()) {
            let _ = fs::remove_dir_all(other.path());
        }
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&version).map_err(|e| e.to_string())?;
        let url = format!("{RELEASES}/v{}/{file}", version!());
        once(&path, &Wanted { url: &url, protocols: "=https", size, quiet: QUIET }, whole, stop, tell)
    }
}

/// The downloads that failed, and when: whoever waited for one of them
/// meanwhile does not try it again, one after another.
static FAILED: Mutex<Vec<(PathBuf, Instant)>> = Mutex::new(Vec::new());

/// Has the file at `path` fetched by one alone, however many computers wait
/// for it, in this process or another: the others are told how far that one
/// is, and go on with what it brought. Where it is stopped, the next of them
/// takes its place, and begins where it ended.
fn once(path: &Path, from: &Wanted, whole: impl Fn(&Path) -> bool, stop: &AtomicBool, tell: &impl Fn(Step)) -> Result<PathBuf, String> {
    let beside = |end: &str| path.with_file_name(format!("{}.{end}", path.file_name().unwrap_or_default().to_string_lossy()));
    let (partial, since) = (beside("part"), Instant::now());
    let far = || tell(Step::Fetching((partial.metadata().map_or(0, |meta| meta.len()) * 100 / from.size).min(99) as u8));
    // It is let go with this file, however this ends.
    let lock = File::options().create(true).truncate(false).write(true).open(beside("lock")).map_err(|e| e.to_string())?;
    while !crate::sys::try_lock(&lock).map_err(|e| e.to_string())? {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        far();
        std::thread::sleep(Duration::from_millis(50));
    }
    let failed = || FAILED.lock().unwrap_or_else(PoisonError::into_inner);
    let no = || Err("Moonship could not be downloaded for it. Check your connection, then try again.".to_owned());
    if whole(path) {
        return Ok(path.to_owned());
    }
    if failed().iter().any(|(of, at)| of == path && *at > since) {
        return no();
    }
    let right = |partial: &Path| if whole(partial) { Ok(()) } else { Err("it is another file".to_owned()) };
    match from.fetch(&partial, right, stop, far) {
        Ok(()) if fs::rename(&partial, path).is_ok() => return Ok(path.to_owned()),
        Err(Ended::Stopped) => return Err("stopped".into()),
        _ => {}
    }
    let mut failed = failed();
    failed.retain(|(of, _)| of != path);
    failed.push((path.to_owned(), Instant::now()));
    no()
}

/// The place of one that is brought up to date, let go as it is over.
pub(super) struct Place(());

static TAKEN: Mutex<usize> = Mutex::new(0);

impl Place {
    /// Waits until one is free: none where it is stopped meanwhile.
    pub(super) fn take(stop: &AtomicBool, tell: &impl Fn(Step)) -> Option<Place> {
        loop {
            {
                let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
                if *taken < AT_ONCE {
                    *taken += 1;
                    return Some(Place(()));
                }
            }
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            tell(Step::Waiting);
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        *TAKEN.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs a script of ours there, feeding it `input`, and gives what it said
/// on both its outputs, and whether it ended well.
fn there(host: &Host, script: &str, input: Option<&Path>, patience: Duration, stop: &AtomicBool, tell: &impl Fn(Step)) -> Result<(bool, String), String> {
    let mut child = worker::ssh(host, &format!("exec /bin/sh -c '{script}'")).map_err(|e| e.to_string())?;
    let (tx, rx) = mpsc::channel::<Option<Vec<u8>>>();
    let listen = |mut pipe: Box<dyn Read + Send>| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut block = [0; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut block) {
                if tx.send(Some(block[..n].to_vec())).is_err() {
                    return;
                }
            }
            let _ = tx.send(None);
        });
    };
    listen(Box::new(child.stdout.take().ok_or("no output")?));
    listen(Box::new(child.stderr.take().ok_or("no output")?));
    let mut stdin = child.stdin.take();
    let (sent, size) = (std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0)), input.and_then(|path| path.metadata().ok()).map_or(0, |meta| meta.len()));
    if let Some(path) = input {
        let mut file = File::open(path).map_err(|e| e.to_string())?;
        let (count, mut pipe) = (sent.clone(), stdin.take().ok_or("no input")?);
        // It goes by itself: what is said there meanwhile is heard.
        std::thread::spawn(move || -> io::Result<()> {
            let mut block = [0; 16 << 10];
            loop {
                let n = file.read(&mut block)?;
                if n == 0 {
                    return pipe.flush();
                }
                pipe.write_all(&block[..n])?;
                count.fetch_add(n as u64, Ordering::Relaxed);
            }
        });
    }
    drop(stdin);
    let (mut said, mut open, mut moved, mut last) = (Vec::new(), 2, 0, Instant::now());
    while open > 0 {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(Some(bytes)) => {
                if said.len() < 64 << 10 {
                    said.extend(bytes);
                }
                last = Instant::now();
            }
            Ok(None) => open -= 1,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => break,
        }
        let now = sent.load(Ordering::Relaxed);
        if now != moved {
            (moved, last) = (now, Instant::now());
            tell(Step::Sending((now * 100 / size.max(1)).min(99) as u8));
        }
        if stop.load(Ordering::Relaxed) {
            end(&mut child);
            return Err("stopped".into());
        }
        if last.elapsed() > patience {
            end(&mut child);
            // As ssh itself says it where it notices first.
            said.extend(b"\nTimeout, server not responding.");
            return Ok((false, String::from_utf8_lossy(&said).into_owned()));
        }
    }
    let well = child.wait().is_ok_and(|status| status.success());
    Ok((well, String::from_utf8_lossy(&said).into_owned()))
}

/// How much room Moonship takes on another computer, unpacked there: the
/// largest of the programs for them, 52.5 MB of 0.58.0, and moonship-link of
/// 6.9 MB, which that one lays down for itself (`road::within`).
pub const ROOM: &str = "60 MB";

/// Whether ssh said that the computer is not reached, or no more: it begins
/// such a line in a way of its own.
fn lost(said: &str) -> bool {
    const SAYS: [&str; 7] = ["ssh: ", "Connection to ", "Connection closed", "Connection reset", "client_loop: ", "kex_exchange_identification: ", "Timeout, server "];
    said.lines().any(|line| SAYS.iter().any(|says| line.trim().starts_with(says)))
}

/// What to say when it did not end well: how far it came tells what failed.
/// `had` where another Moonship was there before.
fn trouble(said: &str, host: &str, had: bool) -> String {
    let reached = |word: &str| said.lines().any(|line| line.trim() == word);
    let has = |words: &[&str]| words.iter().any(|word| said.contains(word));
    if reached(update::PACKAGE) {
        format!("{host} has the whole Moonship. Open it there to update it, then try again.")
    } else if has(&["No space left", "Disk quota", "ENOSPC"]) {
        format!("There is no room for Moonship on {host}. It needs {ROOM}.")
    } else if reached("writing") && (lost(said) || said.trim() == "writing" || has(&["unexpected end of file", "Broken pipe", "Connection reset", "closed by remote host", "lost connection"])) {
        // Until it is placed, what was there is what is there.
        let goes_on = if had && !reached("placing") { " The Moonship that was there goes on." } else { "" };
        format!("The connection to {host} broke on the way.{goes_on}")
    } else if reached("running") && !reached("placing") {
        if has(&["Permission denied", "cannot execute", "not permitted"]) {
            format!("{host} does not let programs run from ~/.local. Ask whoever looks after it.")
        } else {
            format!("Moonship does not run on {host}. Its system may be too old.")
        }
    } else if reached("writing") && has(&["Permission denied", "Read-only", "not permitted", "Not a directory"]) {
        format!("~/.local cannot be written on {host}. Check who owns it there, then try again.")
    } else if lost(said) {
        format!("{host} did not answer. Is it on, and can you reach it with ssh?")
    } else {
        // What ssh or the shell there said last.
        let last = said.lines().rev().map(str::trim).find(|line| !line.is_empty() && !matches!(*line, "writing" | "running" | "placing"));
        last.map_or_else(|| format!("{host} did not answer. Is it on, and can you reach it with ssh?"), |last| format!("{host} said: {}", last.strip_prefix("moonship: ").unwrap_or(last)))
    }
}

/// What came of it there, by the word it said of that: none where it said none.
fn came(said: &str, host: &str) -> Option<Result<(), String>> {
    said.lines().map(str::trim).find_map(|line| {
        if line == update::PLACED {
            Some(Ok(()))
        } else if line == update::FELL {
            Some(Err(format!("Moonship {} could not start on {host}. The one before goes on there.", version!())))
        } else if let Some(at) = line.strip_prefix(update::ANOTHER) {
            Some(Err(format!("Moonship {} is on {host} now, and the terminals there go on in another one, at {at}. Update that one there.", version!())))
        } else {
            line.strip_prefix(update::WAITS).map(|why| Err(update::taken::says_it_waits(Version::current(), why)))
        }
    })
}

/// Puts this version there, or lets the package there update itself.
pub fn place(host: &Host, stop: &AtomicBool, tell: &impl Fn(Step)) -> Result<(), String> {
    let name = host.address.rsplit_once('@').map_or(host.address.as_str(), |(_, name)| name);
    tell(Step::Looking);
    if let Some(bin) = &host.binary {
        // Whoever put it there updates it, and may have: then only the
        // connection is to begin anew.
        let (well, said) = there(host, &format!("exec {bin} --version"), None, SILENT, stop, tell)?;
        if !well {
            return Err(trouble(&said, name, true));
        }
        let version = said.lines().find_map(|line| Version::parse(line.trim().strip_prefix("Moonship ")?));
        if version.is_none_or(|version| version < Version::current()) {
            return Err(format!("You gave {bin} as the Moonship on {name}. Update it there."));
        }
        let (_, said) = there(host, &format!("exec {bin} update --place"), None, SILENT, stop, tell)?;
        return came(&said, name).unwrap_or(Ok(()));
    }
    let (well, said) = there(host, LOOK, None, SILENT, stop, tell)?;
    if !well && (lost(&said) || !said.contains("at /") && Found::read(&said).is_err()) {
        return Err(trouble(&said, name, true));
    }
    let found = Found::read(&said)?;
    if found.version.is_some_and(|version| version >= Version::current()) {
        // What runs there may be older all the same. One that says nothing of
        // it is somebody's own, and then the connection tells.
        let (_, said) = there(host, TAKE, None, SILENT, stop, tell)?;
        return came(&said, name).unwrap_or(Ok(()));
    }
    match found.kind {
        Kind::System if !found.at.is_empty() => Err(format!("The Moonship on {name} is at {}. Update it there.", found.at)),
        Kind::Package => {
            tell(Step::Updating(Instant::now()));
            let (well, said) = there(host, UPDATE, None, PACKAGE, stop, tell)?;
            if well { Ok(()) } else { Err(trouble(&said, name, true)) }
        }
        _ => {
            let file = Servers::find()?.get(program(&found.system, name)?, stop, tell)?;
            tell(Step::Sending(0));
            let (_, said) = there(host, PUT, Some(&file), SILENT, stop, tell)?;
            came(&said, name).unwrap_or_else(|| Err(trouble(&said, name, !found.at.is_empty())))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::tests::{Server, give};
    use std::{net::TcpStream, process::{Command, Stdio}};

    #[test]
    fn what_is_there_is_read_from_a_few_lines() {
        let found = |said: &str| Found::read(said).unwrap();
        let none = found("** WARNING: connection is not using a post-quantum key exchange algorithm.\nWelcome to box\nsystem Linux x86_64\n");
        assert_eq!(none.system, "Linux x86_64");
        assert_eq!((none.version, none.kind), (None, Kind::Alone));
        let old = found("system Linux aarch64\nat /home/ada/.local/bin/moonship\nMoonship 0.5.0\npackage\n");
        assert_eq!((old.version, old.kind), (Version::parse("0.5.0"), Kind::Package));
        let linked = found("system Linux x86_64\nat /home/ada/.local/bin/moonship\nto /home/ada/.local/lib/moonship/bin/moonship\nMoonship 0.17.2\n");
        assert_eq!((linked.version, linked.kind), (Version::parse("0.17.2"), Kind::Alone));
        let own = found("system Linux x86_64\nat /home/ada/.local/bin/moonship\nto /home/ada/moonship/target/release/moonship\nMoonship 0.5.0\n");
        assert_eq!((own.at.as_str(), own.kind), ("/home/ada/moonship/target/release/moonship", Kind::System));
        // What a person wrote to begin theirs, which may lead to ours.
        let wrote = "system Linux x86_64\nat /home/ada/.local/bin/moonship\nscript\nMoonship 0.48.0\n";
        assert_eq!(found(wrote).kind, Kind::System);
        assert_eq!(found(&format!("{wrote}ours\n")).kind, Kind::Alone);
        assert_eq!(found(&format!("{wrote}ours\npackage\n")).kind, Kind::Package);
        assert_eq!(found("system Linux x86_64\nat /usr/bin/moonship\nMoonship 0.16.0\npackage\n").kind, Kind::System);
        assert_eq!(found("system Darwin arm64\nat /Applications/Moonship.app/Contents/MacOS/moonship\nMoonship 0.16.0\n").kind, Kind::Package);
        assert!(Found::read("").is_err() && Found::read("ada@box: Permission denied (publickey).\n").is_err());
    }

    #[test]
    fn what_can_be_put_there_depends_on_the_system() {
        let failed = |system: &str| format!("SSH ended before the remote Moonship answered. moonship: not found on {system}");
        for system in ["Linux x86_64", "Linux aarch64", "Linux amd64", "Darwin arm64"] {
            assert_eq!(absent(&failed(system), "box"), Some(Ok(())), "{system}");
        }
        let refused = |system: &str| absent(&failed(system), "box").unwrap().unwrap_err();
        assert!(refused("Darwin x86_64").ends_with("box has an Intel processor."));
        assert!(refused("FreeBSD amd64").ends_with("box has FreeBSD amd64."));
        assert!(refused("Linux riscv64").ends_with("box has Linux riscv64."));
        assert_eq!(absent("SSH ended before the remote Moonship answered. Permission denied (publickey).", "box"), None);
    }

    #[test]
    fn what_failed_is_told_by_how_far_it_came() {
        for (said, says) in [
            ("writing\ngzip: write error: No space left on device\n", "There is no room for Moonship on box. It needs 60 MB."),
            ("writing\nmkdir: cannot create directory '/home/ada/.local': Permission denied\n", "~/.local cannot be written on box. Check who owns it there, then try again."),
            ("writing\nrunning\nsh: 1: /home/ada/.local/lib/moonship/bin/new.7: Permission denied\n", "box does not let programs run from ~/.local. Ask whoever looks after it."),
            ("writing\nrunning\nFATAL: kernel too old\n", "Moonship does not run on box. Its system may be too old."),
            ("writing\nclient_loop: send disconnect: Broken pipe\n", "The connection to box broke on the way. The Moonship that was there goes on."),
            ("writing\ngzip: stdin: unexpected end of file\n", "The connection to box broke on the way. The Moonship that was there goes on."),
            ("writing\n", "The connection to box broke on the way. The Moonship that was there goes on."),
            ("writing\nrunning\nConnection to box closed by remote host.\n", "The connection to box broke on the way. The Moonship that was there goes on."),
            // Which of the two it has now is seen as it is tried again.
            ("writing\nrunning\nplacing\nConnection to box closed by remote host.\n", "The connection to box broke on the way."),
            ("ssh: connect to host box port 22: Operation timed out\n", "box did not answer. Is it on, and can you reach it with ssh?"),
            ("system Linux x86_64\nTimeout, server not responding.", "box did not answer. Is it on, and can you reach it with ssh?"),
            ("", "box did not answer. Is it on, and can you reach it with ssh?"),
            ("package\n", "box has the whole Moonship. Open it there to update it, then try again."),
            ("moonship: cannot reach the update feed\n", "box said: cannot reach the update feed"),
            ("ada@box: Permission denied (publickey).\n", "box said: ada@box: Permission denied (publickey)."),
        ] {
            assert_eq!(trouble(said, "box", true), says, "{said:?}");
        }
        assert_eq!(trouble("writing\ngzip: stdin: unexpected end of file\n", "box", false), "The connection to box broke on the way.");
    }

    #[test]
    fn the_scripts_hold_no_quote_that_would_end_them() {
        for script in [LOOK, PUT, UPDATE, TAKE] {
            assert!(!script.contains('\''));
            assert!(Command::new("/bin/sh").args(["-n", "-c", script]).status().unwrap().success());
        }
    }

    #[test]
    fn what_came_of_it_there_is_read_from_its_word() {
        assert_eq!(came("writing\nrunning\nMoonship 0.62.0\nplacing\n\n\nplaced\n", "box"), Some(Ok(())));
        let why = |said: &str| came(&format!("placing\n{said}\n"), "box").unwrap().unwrap_err();
        assert_eq!(why("waits no space is left."), format!("Moonship {} is installed and waits to be taken on, as the one that runs could not go on as it: no space is left. Update asks it again.", version!()));
        assert_eq!(why("another /opt/moonship/bin/moonship"), format!("Moonship {} is on box now, and the terminals there go on in another one, at /opt/moonship/bin/moonship. Update that one there.", version!()));
        assert_eq!(why("fell"), format!("Moonship {} could not start on box. The one before goes on there.", version!()));
        // One of before, or that came to no end, says none of them.
        assert_eq!(came("placing\nmoonship: ~/.local cannot be written: Permission denied\n", "box"), None);
    }

    /// The file of a server: five bytes, "whole".
    fn whole(path: &Path) -> bool {
        fs::read(path).is_ok_and(|bytes| bytes == b"whole")
    }

    fn wanted(server: &Server, seconds: u64) -> Wanted<'_> {
        Wanted { url: &server.url, protocols: "=http", size: 5, quiet: Duration::from_secs(seconds) }
    }

    /// A folder for it, away with this.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let folder = Folder(std::env::temp_dir().join(format!("ms-servers-{name}-{}", std::process::id())));
            let _ = fs::remove_dir_all(&folder.0);
            fs::create_dir_all(&folder.0).unwrap();
            folder
        }

        fn file(&self) -> PathBuf {
            self.0.join("moonship-server-linux-x86_64.gz")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Has it taken by four at once, each of them until `stop`: how it ended
    /// for each, and from which byte on the server was asked for it.
    fn four(name: &str, answer: impl Fn(usize, u64, &mut TcpStream) -> io::Result<()> + Send + Sync + 'static, stop: impl Fn(usize, Step) -> bool + Sync) -> (Vec<Result<PathBuf, String>>, Vec<u64>) {
        let (folder, server) = (Folder::new(name), Server::new(answer));
        let ended = std::thread::scope(|scope| {
            let asked: Vec<_> = (0..4).map(|n| {
                let (file, server, stop) = (folder.file(), &server, &stop);
                scope.spawn(move || {
                    // One after another, the first well on its way.
                    std::thread::sleep(Duration::from_millis(60 * n as u64));
                    let stopped = AtomicBool::new(false);
                    let tell = |step| if stop(n, step) { stopped.store(true, Ordering::Relaxed) };
                    once(&file, &wanted(server, 20), whole, &stopped, &tell)
                })
            }).collect();
            asked.into_iter().map(|asked| asked.join().unwrap()).collect()
        });
        (ended, server.asked())
    }

    #[test]
    fn a_program_that_four_computers_wait_for_is_downloaded_once() {
        let wait = || std::thread::sleep(Duration::from_millis(500));
        let (ended, asked) = four("once", move |_, from, client| { wait(); give(client, from, 5, b"whole") }, |_, _| false);
        assert!(ended.iter().all(|ended| ended.as_ref().is_ok_and(|file| file.ends_with("moonship-server-linux-x86_64.gz"))), "{ended:?}");
        assert_eq!(asked, [0]);
        // Nor is what is not there asked for once more by each who waited.
        let (ended, asked) = four("fails", move |_, _, client| { wait(); client.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n") }, |_, _| false);
        assert!(ended.iter().all(|ended| ended.as_ref().is_err_and(|why| why.starts_with("Moonship could not be downloaded for it."))), "{ended:?}");
        assert_eq!(asked, [0; 3]);
    }

    #[test]
    fn a_download_that_is_stopped_for_one_computer_goes_on_for_the_next() {
        let answer = |number: usize, from: u64, client: &mut TcpStream| {
            give(client, from, 5, if number == 0 { b"wh" } else { &b"whole"[from as usize..] })?;
            if number == 0 { client.read(&mut [0]).map(drop) } else { Ok(()) }
        };
        let (ended, asked) = four("stops", answer, |n, step| n == 0 && step == Step::Fetching(40));
        assert_eq!(ended[0], Err("stopped".into()));
        assert!(ended[1..].iter().all(Result::is_ok), "{ended:?}");
        // Where the first one had come to.
        assert_eq!(asked, [0, 2]);
    }

    #[test]
    fn a_download_that_broke_goes_on_with_the_next_press() {
        let (folder, well) = (Folder::new("breaks"), std::sync::Arc::new(AtomicBool::new(false)));
        let is_well = well.clone();
        let server = Server::new(move |number, from, client| match number {
            0 => give(client, from, 5, b"wh"),
            _ if is_well.load(Ordering::Relaxed) => give(client, from, 5, &b"whole"[from as usize..]),
            _ => Ok(()),
        });
        let far = Mutex::new(Vec::new());
        let press = || once(&folder.file(), &wanted(&server, 3), whole, &AtomicBool::new(false), &|step| far.lock().unwrap().push(step));
        assert!(press().is_err_and(|why| why.starts_with("Moonship could not be downloaded for it.")));
        well.store(true, Ordering::Relaxed);
        far.lock().unwrap().clear();
        assert_eq!(press(), Ok(folder.file()));
        assert_eq!((server.asked().last(), far.lock().unwrap().first()), (Some(&2), Some(&Step::Fetching(40))));
    }

    #[test]
    fn at_most_four_are_brought_up_to_date_at_once() {
        let (go, told) = (AtomicBool::new(false), Mutex::new(Vec::new()));
        let tell = |step: Step| told.lock().unwrap().push(step);
        let mut places: Vec<Place> = (0..4).map(|_| Place::take(&go, &|_| {}).unwrap()).collect();
        std::thread::scope(|scope| {
            let fifth = scope.spawn(|| Place::take(&go, &tell).is_some());
            while told.lock().unwrap().is_empty() && !fifth.is_finished() {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(told.lock().unwrap().first(), Some(&Step::Waiting));
            // One that is over makes room.
            drop(places.pop());
            assert!(fifth.join().unwrap());
        });
        // One that waits is stopped at once.
        places.push(Place::take(&go, &|_| {}).unwrap());
        go.store(true, Ordering::Relaxed);
        assert!(Place::take(&go, &|_| {}).is_none());
    }

    /// The very script that ssh runs there, with the connection gone half-way.
    #[test]
    fn a_transfer_that_was_cut_off_changes_nothing_there() {
        let home = Folder::new("cut");
        let (own, release) = (home.0.join(".local/lib/moonship/bin/moonship"), home.0.join("release"));
        fs::create_dir_all(own.parent().unwrap()).unwrap();
        fs::write(&own, "the one there is").unwrap();
        fs::write(&release, "echo Moonship 99.0.0\n".repeat(1000)).unwrap();
        let packed = Command::new("gzip").arg("-c").arg(release).output().unwrap().stdout;
        let mut sh = Command::new("/bin/sh");
        sh.env_clear().env("PATH", "/usr/bin:/bin").env("HOME", &home.0).args(["-c", PUT]);
        let mut put = sh.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        put.stdin.take().unwrap().write_all(&packed[..packed.len() / 2]).unwrap();
        let out = put.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && said.starts_with("writing\n") && !said.contains("running"), "{said}");
        assert_eq!(trouble(&said, "box", true), "The connection to box broke on the way. The Moonship that was there goes on.");
        assert_eq!(fs::read_to_string(&own).unwrap(), "the one there is");
        assert_eq!(fs::read_dir(own.parent().unwrap()).unwrap().count(), 1);
    }
}
