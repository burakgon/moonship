//! Ten ports for each workspace with a folder of its own, so that the
//! servers of two of them run at once (ADR 0056). The Core gives them, and
//! is the only writer of the private file that keeps them; the worker tells
//! which of them something has.
use super::catalog::{path_ok, read_private, text};
use crate::restore;
use crate::sys::Waits as _;
use crate::wire::{Reader, Writer};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

/// How many a workspace has, the first a multiple of it.
pub(crate) const TEN: u16 = 10;
/// Where they are: over the ports that servers have by themselves, and
/// under those that Linux (32768 on) and a Mac (49152 on) give out for
/// connections.
const FIRST: u16 = 20_000;
const END: u16 = 32_000;
/// Kubernetes has its services from here on, so these are given last.
const LATE: u16 = 30_000;
/// Servers at home between them, which a person may start any day: their
/// tens are never given.
const KNOWN: [u16; 14] = [
    20880, // Dubbo
    22000, // Syncthing
    24224, // Fluentd
    24678, // Vite, for the page it reloads
    25565, // Minecraft
    25672, // RabbitMQ, between its nodes
    26257, // CockroachDB
    26379, // Redis Sentinel
    27017, // MongoDB
    28015, // RethinkDB
    29015, // RethinkDB, between its nodes
    29092, // Kafka, for clients outside its container
    29418, // Gerrit
    30303, // Ethereum
];
const VERSION: u8 = 1;
const MAX_BYTES: usize = 1 << 20;
const NONE_LEFT: &str = "No other ports are free on this computer.";
pub(super) const NONE: &str = "This workspace has no ports of its own.";
const NOT_KEPT: &str = "Cannot save this workspace’s ports. Check your Moonship state folder.";

/// What tells a program its workspace's first port: always the first, for
/// scripts that count on from it.
const OURS: &str = "MOONSHIP_PORT";
/// What says the same where nothing of the person's does: `PORT`, which
/// Next, Rails and many other servers read, and Conductor's own name, which
/// the scripts written for it have.
const THEIRS: [&str; 2] = ["PORT", "CONDUCTOR_PORT"];

/// Takes out of the environment of a program in one Terminal what tells the
/// ports of that one's workspace, before another Terminal gets it. A `PORT`
/// that a person set there stays.
pub(crate) fn take_out(env: &mut Vec<(String, String)>) {
    let Some((_, ours)) = env.iter().find(|(name, _)| name == OURS).cloned() else { return };
    env.retain(|(name, value)| name != OURS && (*value != ours || !THEIRS.contains(&name.as_str())));
}

/// Tells a program the ten ports from `first` on. What its project, its
/// profile or its shell says of `PORT` stays.
pub(crate) fn tell(env: &mut Vec<(String, String)>, first: u16) {
    env.retain(|(name, _)| name != OURS);
    env.push((OURS.into(), first.to_string()));
    for name in THEIRS {
        if !env.iter().any(|(known, _)| known == name) {
            env.push((name.into(), first.to_string()));
        }
    }
}

/// What says this process a port where it has a workspace's, a person's own
/// `PORT` too: for an agent whose commands do not run in the environment it
/// was started in.
pub(crate) fn said() -> Vec<&'static str> {
    if std::env::var_os(OURS).is_none() {
        return Vec::new();
    }
    [OURS].into_iter().chain(THEIRS).filter(|name| std::env::var_os(name).is_some()).collect()
}

/// Which names in an environment tell the ports Moonship gave a workspace:
/// not a `PORT` of the person's own.
pub(crate) fn told_in(variable: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<&'static str> {
    let Some(ours) = variable(OURS) else { return Vec::new() };
    [OURS].into_iter().chain(THEIRS.into_iter().filter(|name| variable(name).as_ref() == Some(&ours))).collect()
}

/// Keeps the ports this process was told from a program that goes on for
/// other workspaces as well: the server that every Codex shares would tell
/// them all those of the one it was started in first. A `PORT` that the
/// shell's own files gave `command` since stays.
pub(crate) fn withhold(command: &mut std::process::Command) {
    let has = |name: &str| command.get_envs().find(|(known, _)| *known == name).map_or_else(|| std::env::var_os(name), |(_, value)| value.map(ToOwned::to_owned));
    for name in told_in(has) {
        command.env_remove(name);
    }
}

/// Every ten there is, in the order they are given: up from a place that is
/// each account's own, round to it again, then those from [`LATE`] on. Two
/// accounts of one computer do not see each other's workspaces, only the
/// servers that run, and so begin far apart.
fn order(account: u32) -> impl Iterator<Item = u16> {
    const EARLY: u16 = (LATE - FIRST) / TEN;
    let start = (account % u32::from(EARLY) * 134 % u32::from(EARLY)) as u16;
    let tens = (0..EARLY).map(move |n| (start + n) % EARLY).chain(EARLY..(END - FIRST) / TEN);
    tens.map(|n| FIRST + n * TEN).filter(|first| !KNOWN.iter().any(|port| port - port % TEN == *first))
}

/// Whether something on this computer has one of the ten from `first` on.
pub(super) fn taken(first: u16) -> bool {
    (first..first + TEN).any(crate::sys::port_taken)
}

/// Which folder has which ten. The ten is the folder's: workspaces that
/// share one share its files, and the server that runs on them.
pub(super) type Tens = BTreeMap<String, u16>;

#[derive(Default, Clone)]
struct Data {
    given: Tens,
    /// The tens a folder had once, the longest free first: given again last
    /// of all, as a page or a script may still name them.
    freed: Vec<u16>,
}

impl Data {
    /// The next ten of which `taken` holds of none.
    fn next(&self, taken: impl Fn(u16) -> bool) -> Option<u16> {
        let had: BTreeSet<u16> = self.given.values().chain(&self.freed).copied().collect();
        let new = order(crate::sys::uid()).filter(|first| !had.contains(first));
        new.chain(self.freed.iter().copied()).find(|first| !taken(*first))
    }

    fn give(&mut self, folder: &str, first: u16) {
        self.freed.retain(|freed| *freed != first);
        self.given.insert(folder.to_owned(), first);
    }

    fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(VERSION);
        write_tens(&mut w, &self.given);
        w.u32(self.freed.len() as u32);
        for first in &self.freed {
            w.u32((*first).into());
        }
        w.finish()
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        if r.u32()? as usize != r.0.len() || r.u8()? != VERSION {
            return None;
        }
        let given = read_tens(&mut r)?;
        let mut seen: BTreeSet<u16> = given.values().copied().collect();
        let mut freed = Vec::new();
        for _ in 0..r.u32()? {
            freed.extend(ten(r.u32()?).filter(|first| seen.insert(*first)));
        }
        r.0.is_empty().then_some(Self { given, freed })
    }
}

/// Whether these bytes are a file of this version's.
pub(super) fn reads(bytes: &[u8]) -> bool {
    Data::decode(bytes).is_some()
}

/// Whether they say that a folder has some.
pub(super) fn gives(bytes: &[u8]) -> bool {
    Data::decode(bytes).is_some_and(|data| !data.given.is_empty())
}

/// The tens the Core gave, in the file beside its catalog.
#[derive(Default)]
pub(super) struct Ports {
    /// None where the catalog did not read: then nothing is given.
    path: Option<PathBuf>,
    data: Data,
    /// The file is there and could not be read.
    unread: bool,
}

impl Ports {
    /// What an earlier Core gave. Numbers can be given anew, so a file that
    /// does not say them is no reason to give none.
    pub fn load(path: Option<PathBuf>) -> Self {
        let read = path.as_deref().map_or(Ok(None), |path| read_private(path, MAX_BYTES));
        let unread = read.is_err();
        let data = read.ok().flatten().and_then(|bytes| Data::decode(&bytes)).unwrap_or_default();
        Self { path, data, unread }
    }

    /// One that could not be read is asked for again before anything is given
    /// or freed: a folder would have another ten than the one it has in it.
    fn reads(&mut self) -> bool {
        if self.unread {
            *self = Self::load(self.path.take());
        }
        !self.unread
    }

    pub fn tens(&self) -> &Tens {
        &self.data.given
    }

    /// The ten of `folder`: the one it has, whatever runs there now, or else
    /// the next of which `taken` holds of none. None where none is left, or
    /// it cannot be kept: after a restart it would be another.
    pub fn give(&mut self, folder: &str, taken: impl Fn(u16) -> bool) -> Option<u16> {
        if !self.reads() {
            return None;
        }
        if let Some(first) = self.data.given.get(folder) {
            return Some(*first);
        }
        let first = self.data.next(taken)?;
        let mut data = self.data.clone();
        data.give(folder, first);
        self.save(data).then_some(first)
    }

    /// Another ten for `folder`, whose own something else has.
    pub fn other(&mut self, folder: &str, taken: impl Fn(u16) -> bool) -> Result<u16, String> {
        let old = *self.data.given.get(folder).ok_or(NONE)?;
        let first = self.data.next(taken).ok_or(NONE_LEFT)?;
        let mut data = self.data.clone();
        data.give(folder, first);
        data.freed.push(old);
        if self.save(data) { Ok(first) } else { Err(NOT_KEPT.into()) }
    }

    /// The folder `from` is at `to` now: those in it have the tens they had.
    /// Tells whether the disk has that.
    pub fn moved(&mut self, from: &str, to: &str) -> bool {
        if !self.reads() {
            return false;
        }
        let goes = |(folder, first): (&String, &u16)| {
            let mut folder = folder.clone();
            super::repositories::follow(&mut folder, from, to);
            (folder, *first)
        };
        let given: Tens = self.data.given.iter().map(goes).collect();
        given == self.data.given || self.save(Data { given, freed: self.data.freed.clone() })
    }

    /// The tens given before another list took the place of the Core's own stay
    /// those of the folders that `stays` holds of.
    pub fn take_in(&mut self, before: &Self, stays: impl Fn(&str) -> bool) {
        if !self.reads() {
            return;
        }
        let mut data = self.data.clone();
        for (folder, first) in before.data.given.iter().filter(|(folder, _)| stays(folder)) {
            if !data.given.contains_key(folder) && !data.given.values().any(|given| given == first) {
                data.give(folder, *first);
            }
        }
        if data.given != self.data.given {
            self.save(data);
        }
    }

    /// Frees the ten of each folder that `stays` does not hold of. Where
    /// that cannot be written, the next Core does it as it loads.
    pub fn sweep(&mut self, stays: impl Fn(&str) -> bool) {
        self.reads();
        let (given, gone): (Tens, Tens) = self.data.given.clone().into_iter().partition(|(folder, _)| stays(folder));
        if !gone.is_empty() {
            let freed = self.data.freed.iter().copied().chain(gone.into_values()).collect();
            self.save(Data { given, freed });
        }
    }

    fn save(&mut self, data: Data) -> bool {
        let kept = self.path.as_ref().is_some_and(|path| restore::keep(path, &data.encode()).is_ok());
        if kept {
            self.data = data;
        }
        kept
    }
}

fn ten(first: u32) -> Option<u16> {
    u16::try_from(first).ok().filter(|first| (FIRST..END).contains(first) && first.is_multiple_of(TEN))
}

fn write_tens(w: &mut Writer, tens: &Tens) {
    w.u32(tens.len() as u32);
    for (folder, first) in tens {
        w.str(folder).u32((*first).into());
    }
}

/// A folder that can be none, and a ten that none has or two have, costs the
/// others nothing.
fn read_tens(r: &mut Reader<'_>) -> Option<Tens> {
    let (mut tens, mut seen) = (Tens::new(), BTreeSet::new());
    for _ in 0..r.u32()? {
        let (folder, first) = (text(r.bytes()?).filter(|folder| path_ok(folder)), ten(r.u32()?));
        tens.extend(folder.zip(first).filter(|(_, first)| seen.insert(*first)));
    }
    Some(tens)
}

/// The tens as the Core tells them to its worker, which finds each
/// workspace's by its folder: the bytes of a section of the list.
pub(super) fn section(tens: &Tens) -> Vec<u8> {
    let mut w = Writer::default();
    write_tens(w.tag(VERSION), tens);
    // Without the frame's length and tag.
    w.finish().split_off(5)
}

pub(super) fn read(section: &[u8]) -> Option<Tens> {
    let mut r = Reader(section);
    let tens = read_tens(&mut r)?;
    r.end(tens)
}

/// The first port of workspace `id`, where the Core gave it any.
pub(super) fn first(core: &mut UnixStream, id: &str) -> Result<Option<u16>, String> {
    Ok(super::exchange(core, false, &["ports-of", id])?.parse().ok())
}

/// What an agent is told of `PORT` whose commands run in an environment that
/// may be another Terminal's, as one server runs those of every Codex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Here {
    /// The first of its workspace's own.
    First(u16),
    /// The person's, which wins as it does in a Terminal.
    Theirs(u16),
    /// None: the one its commands find is another workspace's.
    Another,
}

/// What such commands find where it is another workspace's.
const ANOTHERS: &str = "another";

impl Here {
    /// By what a Terminal has in `folder`, in its order: what its `profile`
    /// gives, what the shell's own files say, which its commands `found`,
    /// what its project gives, and the `first` of its workspace's. Nothing
    /// where they find the right one, or none is meant to be there.
    pub fn of(first: Option<u16>, profile: &[(String, String)], folder: &str, found: &str) -> Option<Self> {
        if first.is_none() && found != ANOTHERS {
            return None;
        }
        let port = |all: &[(String, String)]| all.iter().find(|(name, _)| name == "PORT").map(|(_, port)| port.clone());
        let theirs = match port(profile) {
            // The Terminal their server began in may have it of its project.
            None if !matches!(found, "" | ANOTHERS) && !super::settings::says("PORT", found) => return None,
            None => port(&super::settings::variables_for(folder)),
            theirs => theirs,
        };
        match (theirs, first) {
            (Some(port), _) => port.parse().ok().map(Self::Theirs),
            (None, Some(first)) => Some(Self::First(first)),
            (None, None) => Some(Self::Another),
        }
    }

    /// As the Core answers it.
    pub fn word(self) -> String {
        match self {
            Self::First(port) => port.to_string(),
            Self::Theirs(port) => format!("theirs {port}"),
            Self::Another => ANOTHERS.into(),
        }
    }

    fn read(word: &str) -> Option<Self> {
        match word.strip_prefix("theirs ") {
            Some(port) => port.parse().ok().map(Self::Theirs),
            None if word == ANOTHERS => Some(Self::Another),
            None => word.parse().ok().map(Self::First),
        }
    }
}

/// The same for this program, as the Core has it: by the Terminal it works
/// for, or by its folder where nobody knows that yet.
pub(crate) fn here(terminal: Option<u32>) -> Option<Here> {
    let folder = std::env::current_dir().ok()?;
    // What a profile gave the Terminal this environment is of is no other's:
    // the Core knows the profile of each.
    let kept = || std::env::var(crate::profiles::KEEP).is_ok_and(|names| names.split(',').any(|name| name == "PORT"));
    let found = match std::env::var("PORT") {
        Ok(_) if told_in(|name| std::env::var_os(name)).contains(&"PORT") => ANOTHERS.to_owned(),
        Ok(port) if terminal.is_none() || !kept() => port,
        _ => String::new(),
    };
    let terminal = terminal.map(|id| id.to_string()).unwrap_or_default();
    let mut core = crate::cli::connect_running().ok()??;
    core.writes_within(Some(crate::cli::OWNER)).ok()?;
    core.reads_within(Some(crate::cli::OWNER)).ok()?;
    Here::read(&super::exchange(&mut core, false, &["ports-in", &terminal, folder.to_str()?, &found]).ok()?)
}

/// `projects ports ID`: the ten of a workspace and what has each of them
/// now; with `other`, a new ten first, in place of its own.
pub(super) fn answer(mut core: UnixStream, id: &str, other: bool) -> Result<String, String> {
    if other {
        super::exchange(&mut core, false, &["ports-other", id])?;
    }
    let Some(first) = first(&mut core, id)? else { return Ok(r#"{"version":1}"#.into()) };
    // Who is asked only where a port is taken: most often none is.
    let taken: Vec<u16> = (first..first + TEN).filter(|port| crate::sys::port_taken(*port)).collect();
    let holders = if taken.is_empty() { BTreeMap::new() } else { crate::bridge::preview::holders(&mut core, first, first + TEN - 1) };
    let rows = taken.iter().map(|port| {
        // The system tells no one of another account's program.
        let holder = holders.get(port);
        let program = holder.map(|holder| format!(r#","program":{}"#, crate::json::quoted(&holder.program))).unwrap_or_default();
        let terminal = holder.and_then(|holder| holder.terminal).map(|terminal| format!(r#","terminal":{terminal}"#)).unwrap_or_default();
        format!(r#"{{"port":{port}{program}{terminal}}}"#)
    });
    Ok(format!(r#"{{"version":1,"port":{first},"inUse":[{}]}}"#, rows.collect::<Vec<_>>().join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("ms-ports-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir(&folder).unwrap();
            Self(folder)
        }

        fn ports(&self) -> Ports {
            Ports::load(Some(self.0.join("restore.projects.ports")))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn free(_: u16) -> bool {
        false
    }

    #[test]
    fn a_thousand_workspaces_have_a_ten_each_and_the_same_after_a_restart() {
        let folder = Folder::new("many");
        let mut ports = folder.ports();
        let tens: Vec<u16> = (0..1024).map(|n| ports.give(&format!("/w/{n}"), free).unwrap()).collect();
        let once: BTreeSet<u16> = tens.iter().copied().collect();
        assert_eq!(once.len(), 1024);
        assert!(once.iter().all(|first| (FIRST..END).contains(first) && first % 10 == 0));
        // MongoDB's is nobody's, and Kubernetes' come only when no other is
        // left: there are 987 before them.
        assert!(once.iter().all(|first| !(first..&(first + TEN)).contains(&&27017)));
        let late = tens.iter().position(|first| *first >= LATE).unwrap();
        assert_eq!(late, 1000 - KNOWN.iter().filter(|port| **port < LATE).count());
        assert!(tens[late..].iter().all(|first| *first >= LATE));
        // The next Core gives each what it had, and a new one another.
        let mut ports = folder.ports();
        assert_eq!((0..1024).map(|n| ports.give(&format!("/w/{n}"), free).unwrap()).collect::<Vec<_>>(), tens);
        assert!(!once.contains(&ports.give("/w/new", free).unwrap()));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(folder.0.join("restore.projects.ports")).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn a_ten_with_a_taken_port_goes_to_nobody_and_a_freed_one_comes_last() {
        crate::restore::steps::leave_unflushed();
        let folder = Folder::new("taken");
        let mut ports = folder.ports();
        let all: Vec<u16> = order(crate::sys::uid()).collect();
        // Any of the ten, the last too.
        let busy = all[0] + 9;
        let first = ports.give("/w/a", |first| (first..first + TEN).contains(&busy)).unwrap();
        assert_eq!(first, all[1]);
        // What it has stays its own, whatever runs there now.
        assert_eq!(ports.give("/w/a", |_| true), Some(first));
        // Deleted, its ten waits behind every one that nobody had.
        assert_eq!(ports.give("/w/b", free), Some(all[0]));
        ports.sweep(|folder| folder == "/w/b");
        assert_eq!(*ports.tens(), Tens::from([("/w/b".to_owned(), all[0])]));
        for n in 0..all.len() - 2 {
            assert_ne!(ports.give(&format!("/w/{n}"), free), Some(first));
        }
        assert_eq!(folder.ports().give("/w/last", free), Some(first));
        // Then there is none, and the workspace opens without.
        assert_eq!(folder.ports().give("/w/more", free), None);
    }

    #[test]
    fn other_ports_are_another_ten_and_the_old_one_stays_where_there_is_none() {
        let folder = Folder::new("other");
        let mut ports = folder.ports();
        let first = ports.give("/w/a", free).unwrap();
        let other = ports.other("/w/a", free).unwrap();
        assert_ne!(other, first);
        assert_eq!(folder.ports().tens()["/w/a"], other);
        // Nothing else is free: it keeps what it has, and says so.
        assert_eq!(ports.other("/w/a", |ten| ten != other), Err(NONE_LEFT.to_owned()));
        assert_eq!((ports.tens()["/w/a"], folder.ports().tens()["/w/a"]), (other, other));
        assert_eq!(ports.other("/w/none", free), Err(NONE.to_owned()));
        // Where nothing can be kept, nothing is given.
        assert_eq!(Ports::load(None).give("/w/a", free), None);
    }

    #[test]
    fn a_file_that_does_not_read_is_begun_anew() {
        let folder = Folder::new("damaged");
        let first = folder.ports().give("/w/a", free).unwrap();
        let file = folder.0.join("restore.projects.ports");
        let whole = std::fs::read(&file).unwrap();
        assert_eq!(Data::decode(&whole).unwrap().given["/w/a"], first);
        assert!(Data::decode(&whole[..whole.len() - 1]).is_none());
        // One ten for two folders, a port that no workspace has and what is no
        // folder cost that folder its ten, and no other.
        let of = |given: &[(&str, u16)]| Data { given: given.iter().map(|(folder, first)| ((*folder).to_owned(), *first)).collect(), freed: vec![first, first + TEN] };
        for odd in [("/w/b", first), ("/w/b", 3000), ("w/b", first + 2 * TEN)] {
            let read = Data::decode(&of(&[("/w/a", first), odd]).encode()).unwrap();
            assert_eq!((read.given, read.freed), (Tens::from([("/w/a".to_owned(), first)]), vec![first + TEN]), "{odd:?}");
        }
        std::fs::write(&file, b"damaged").unwrap();
        assert_eq!(folder.ports().give("/w/b", free), Some(first));
    }

    #[test]
    fn a_file_that_cannot_be_read_for_a_moment_gives_nobody_another_ten() {
        use std::os::unix::fs::PermissionsExt;
        let folder = Folder::new("moment");
        let first = folder.ports().give("/w/a", free).unwrap();
        let mode = |mode| std::fs::set_permissions(folder.0.join("restore.projects.ports"), std::fs::Permissions::from_mode(mode)).unwrap();
        mode(0o200);
        let mut ports = folder.ports();
        assert_eq!((ports.give("/w/b", free), ports.other("/w/a", free)), (None, Err(NONE.into())));
        assert!(!ports.moved("/w/a", "/else/a"), "a project that moves waits for it");
        ports.sweep(|_| false);
        mode(0o600);
        assert_eq!(ports.give("/w/b", free), Some(first + TEN));
        assert_eq!(folder.ports().tens().get("/w/a"), Some(&first));
    }

    #[test]
    fn the_first_port_is_told_under_every_name_and_a_persons_own_stays() {
        let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect::<Vec<_>>();
        let mut told = env(&[("HOME", "/h")]);
        tell(&mut told, 21340);
        assert_eq!(told, env(&[("HOME", "/h"), ("MOONSHIP_PORT", "21340"), ("PORT", "21340"), ("CONDUCTOR_PORT", "21340")]));
        // What a Terminal of another workspace, or of none, gets of it.
        take_out(&mut told);
        assert_eq!(told, env(&[("HOME", "/h")]));
        let mut own = env(&[("PORT", "4000")]);
        tell(&mut own, 21340);
        assert_eq!(own, env(&[("PORT", "4000"), ("MOONSHIP_PORT", "21340"), ("CONDUCTOR_PORT", "21340")]));
        take_out(&mut own);
        assert_eq!(own, env(&[("PORT", "4000")]));
        // Without ports of Moonship's nothing is anybody else's.
        let mut shell = env(&[("PORT", "3000"), ("CONDUCTOR_PORT", "55000")]);
        take_out(&mut shell);
        assert_eq!(shell, env(&[("PORT", "3000"), ("CONDUCTOR_PORT", "55000")]));
    }

    #[test]
    fn two_accounts_begin_at_different_tens() {
        let begin = |account| order(account).next().unwrap();
        assert_eq!((begin(501), begin(1000)), (21340, 20000));
        assert_ne!(begin(501), begin(502));
        // Each goes round to all of them.
        assert_eq!(order(501).collect::<BTreeSet<_>>(), order(1000).collect::<BTreeSet<_>>());
        assert_eq!(order(501).count(), usize::from((END - FIRST) / TEN) - KNOWN.len());
    }
}
