//! Which version of each agent a profile runs on this computer, which is
//! the newest that the way it was installed would bring, and the command
//! that brings it: the version as the agent's own program tells it, the
//! way from where its file really is, the newest from one address for
//! each way. Moonship runs that command only when a person asks, in a
//! Terminal on that computer: one nobody sees until it asks something, kept
//! by its Core (`updates`, ADR 0069), or one in front, for a window of
//! before.

mod newest;
pub(crate) mod way;

use crate::agents::Agent;
use crate::chat::js::J;
use crate::update::Version;
use crate::updates::run::{Came, Runner};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use way::{Here, Way};

/// How long `PROGRAM --version` has to answer, and the most it may say.
const LIMIT: Duration = Duration::from_secs(10);
const MOST: usize = 4096;
/// How long, in seconds, a version found is told again before it is asked
/// anew: the newest of its address, and the installed one of a file that
/// did not change; how long an address that could not tell one is not
/// asked again, and an installed version that could not be read is told
/// so before it is read again.
const FOUND_KEPT: u64 = 3600;
const MISS_KEPT: u64 = 60;
/// The folders of version managers whose program for an agent stays the
/// same file while the version it runs changes: a link to the manager's
/// own program (mise, Volta) or a script of its own (asdf).
const SHIMS: [&str; 3] = ["/mise/shims/", "/.volta/bin/", "/.asdf/shims/"];

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// How a profile's version stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Current,
    Behind,
    /// One of the two versions could not be told, or they do not compare.
    Unknown,
    /// The profile's program is not there.
    Missing,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Current => "current",
            State::Behind => "behind",
            State::Unknown => "unknown",
            State::Missing => "missing",
        }
    }
}

/// Whether `installed` is behind `newest`: only where both are three
/// numbers. One newer than its channel's is current.
pub fn compare(installed: Option<&str>, newest: Option<&str>) -> State {
    match (installed.and_then(Version::parse), newest.and_then(Version::parse)) {
        (Some(installed), Some(newest)) if installed < newest => State::Behind,
        (Some(_), Some(_)) => State::Current,
        _ => State::Unknown,
    }
}

/// The first version in what a program printed, as T3 Code finds it with
/// `\bv?(\d+\.\d+\.\d+)\b`: three numbers, a `v` before them or none, at
/// the edges of a word. Codex says `codex-cli 0.178.0`.
pub fn scan(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    for start in 0..bytes.len() {
        if !word(bytes[start]) || start > 0 && word(bytes[start - 1]) {
            continue;
        }
        let begin = start + usize::from(bytes[start] == b'v');
        let mut at = begin;
        let whole = (0..3).all(|part| {
            let digits = bytes[at..].iter().take_while(|b| b.is_ascii_digit()).count();
            at += digits;
            let dot = part < 2 && bytes.get(at) == Some(&b'.');
            at += usize::from(dot);
            digits > 0 && (part == 2 || dot)
        });
        if whole && bytes.get(at).is_none_or(|&b| !word(b)) {
            return Some(&text[begin..at]);
        }
    }
    None
}

/// What a version reading tells of one profile.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub profile: String,
    /// The program as the profile runs it; empty where none was found.
    pub program: String,
    pub installed: Option<String>,
    pub newest: Option<String>,
    pub state: State,
    pub way: Option<Way>,
    /// Why something could not be told, in a sentence of Moonship's.
    pub said: Option<String>,
    /// How many Terminals here run the same program and work or wait now.
    pub busy: usize,
    /// When the oldest of what it tells was read, in seconds since 1970.
    pub read: u64,
}

impl Reading {
    /// One line of JSON, with nothing for what there is nothing to say of.
    pub fn json(&self) -> String {
        let command = self.way.as_ref().map(Way::command).unwrap_or_default();
        let method = self.way.as_ref().map_or("", |way| way.method.word());
        let mut told = J::obj().with("profile", self.profile.as_str());
        let said = [
            ("program", self.program.as_str()),
            ("installed", self.installed.as_deref().unwrap_or_default()),
            ("newest", self.newest.as_deref().unwrap_or_default()),
            ("state", self.state.word()),
            ("method", method),
            ("command", &command),
        ];
        for (key, value) in said.into_iter().filter(|(_, value)| !value.is_empty()) {
            told.set(key, value);
        }
        told.set("runs", self.way.as_ref().is_some_and(|way| way.runs && !way.words.is_empty()));
        if self.way.as_ref().is_some_and(|way| way.beside) {
            told.set("beside", true);
        }
        if let Some(said) = self.said.as_deref().filter(|said| !said.is_empty()) {
            told.set("said", said);
        }
        told.with("busy", self.busy).with("read", self.read).text()
    }

    /// That `profile` could not be read at all, and why.
    fn failed(profile: &str, why: String) -> Reading {
        Reading { profile: profile.to_owned(), program: String::new(), installed: None, newest: None, state: State::Unknown, way: None, said: Some(why), busy: 0, read: now() }
    }
}

/// What a window reads of a profile's version, as its computer told it in
/// a line of `Reading::json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Told {
    pub installed: String,
    pub newest: String,
    /// current, behind, unknown or missing.
    pub state: String,
    /// The program, by which two profiles that run one are known.
    pub program: String,
    /// The command that brings the newest, as a person types it: empty
    /// where none is known.
    pub command: String,
    /// Whether Moonship runs that command when it is asked to.
    pub runs: bool,
    /// How many agents of the program were at work there when it was read.
    pub busy: usize,
    /// How it was installed, as `Method::word` says it: empty where that
    /// is not known.
    pub method: String,
    /// Whether its newest is laid beside the one there is, so that no agent
    /// at work can come to harm.
    pub beside: bool,
    /// What else there is to say of it, as why something could not be told.
    pub said: String,
}

impl Told {
    pub fn parse(line: &str) -> Option<Told> {
        let told = J::parse(line)?;
        let said = |key: &str| told.str(key).unwrap_or_default().to_owned();
        told.str("profile")?;
        Some(Told {
            installed: said("installed"),
            newest: said("newest"),
            state: said("state"),
            program: said("program"),
            command: said("command"),
            runs: told.flag("runs"),
            busy: told.num("busy").filter(|busy| *busy >= 0.).map_or(0, |busy| busy as usize),
            method: said("method"),
            beside: told.flag("beside"),
            said: said("said"),
        })
    }

    /// Whether Moonship can bring the newest itself.
    pub fn updatable(&self) -> bool {
        self.state == "behind" && self.runs && !self.command.is_empty()
    }
}

/// A number for `text`, by which its reading is kept: a variable may be a
/// key, and a path may be long.
pub(crate) fn number(text: &str) -> u64 {
    let mut number = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text.bytes() {
        number = (number ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    number
}

/// What `ask` tells, kept in `file` as the time it was told and its text:
/// told again while `young` says so of them, unless `fresh`. One asks at a
/// time: who comes while another asks waits up to `patience` and is told
/// what that one tells. `ask` is given what was kept before. With no
/// folder to keep it in, asked each time.
pub(crate) fn keep(file: Option<&Path>, fresh: bool, patience: Duration, young: impl Fn(u64, &str) -> bool, ask: impl FnOnce(Option<&str>) -> String) -> (u64, String) {
    let Some(file) = file else { return (now(), ask(None)) };
    let asking = file.with_extension("asking");
    let kept = || {
        let text = std::fs::read_to_string(file).ok()?;
        let (read, told) = text.split_once('\n')?;
        Some((read.parse::<u64>().ok()?, told.to_owned()))
    };
    let began = std::time::SystemTime::now();
    if !fresh && let Some(told) = kept().filter(|(read, told)| young(*read, told)) {
        return told;
    }
    let written_since = || std::fs::metadata(file).and_then(|file| file.modified()).is_ok_and(|at| at >= began);
    let waiting = Instant::now();
    let (mut mine, mut waited) = (false, false);
    while waiting.elapsed() < patience {
        let opened = std::fs::OpenOptions::new().write(true).create_new(true).open(&asking);
        mine = opened.is_ok();
        if waited && written_since() && let Some(told) = kept() {
            if mine {
                let _ = std::fs::remove_file(&asking);
            }
            return told;
        }
        if mine || opened.is_err_and(|e| e.kind() != std::io::ErrorKind::AlreadyExists) {
            break;
        }
        waited = true;
        // One that asked and is gone left it behind.
        let left = std::fs::metadata(&asking).and_then(|asking| asking.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > patience);
        if left {
            let _ = std::fs::remove_file(&asking);
        } else {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let before = kept();
    let told = ask(before.as_ref().map(|(_, told)| told.as_str()));
    let read = now();
    static WRITES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let partial = file.with_extension(format!("{}-{}", std::process::id(), WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    if std::fs::write(&partial, format!("{read}\n{told}")).and_then(|()| std::fs::rename(&partial, file)).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    if mine {
        let _ = std::fs::remove_file(&asking);
    }
    (read, told)
}

/// The newest version an address told, and when; with why the last time it
/// was asked it told none, the version found before that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newest {
    pub version: Option<String>,
    /// When that version was found, or when the address was last asked.
    pub read: u64,
    pub missed: Option<String>,
}

/// The newest version `ask` finds at `address`, kept in `folder`: one found
/// for an hour, a miss for a minute, and the last one found through a miss.
pub fn newest_in(folder: Option<&Path>, address: &str, fresh: bool, ask: impl FnOnce() -> Result<String, String>) -> Newest {
    let file = folder.map(|folder| folder.join(format!("n{:016x}", number(address))));
    let parts = |text: &str| {
        let mut parts = text.splitn(3, '\t');
        let version = parts.next().unwrap_or_default().to_owned();
        let found = parts.next().and_then(|found| found.parse::<u64>().ok()).unwrap_or(0);
        (version, found, parts.next().unwrap_or_default().to_owned())
    };
    let young = |read: u64, text: &str| now().saturating_sub(read) < if parts(text).2.is_empty() { FOUND_KEPT } else { MISS_KEPT };
    let (checked, text) = keep(file.as_deref(), fresh, LIMIT + Duration::from_secs(5), young, |before| match ask() {
        Ok(version) => format!("{version}\t{}\t", now()),
        Err(why) => {
            let (version, found, _) = before.map(parts).unwrap_or_default();
            format!("{version}\t{found}\t{}", why.replace(['\t', '\n'], " "))
        }
    });
    let (version, found, missed) = parts(&text);
    let version = Some(version).filter(|version| !version.is_empty());
    Newest { read: if version.is_some() { found } else { checked }, version, missed: Some(missed).filter(|missed| !missed.is_empty()) }
}

/// What tells one state of a program's file from another: its real path,
/// size, time of change and inode, as T3 Code tells them.
pub(crate) fn stamp(real: &Path) -> String {
    use std::os::unix::fs::MetadataExt;
    let told = std::fs::metadata(real).map(|file| format!("{}:{}:{}.{}:{}", real.display(), file.len(), file.mtime(), file.mtime_nsec(), file.ino())).unwrap_or_default();
    format!("{:016x}", number(&told))
}

/// Whether `program` is run through a version manager's shim, whose file
/// tells nothing of the version it runs.
fn shimmed(program: &Path) -> bool {
    way::hops(program).iter().any(|hop| {
        let hop = hop.to_string_lossy().to_ascii_lowercase();
        SHIMS.iter().any(|shim| hop.contains(shim))
    })
}

/// The installed version `ask` reads of `program`, whose file is `real`,
/// kept in `folder` until that file changes, and an hour at most; one that
/// could not be read is read again after a minute. Through a shim it is
/// read each time, by one asker of those that ask at once. When it was
/// read, and it or why not.
pub fn installed_in(folder: Option<&Path>, program: &Path, real: &Path, fresh: bool, ask: impl FnOnce() -> Result<String, String>) -> (u64, Result<String, String>) {
    let stamp = stamp(real);
    let file = folder.map(|folder| folder.join(format!("i{:016x}", number(&program.to_string_lossy()))));
    let young = |read: u64, text: &str| {
        let mut parts = text.splitn(3, '\t');
        let kept = if parts.next() != Some(stamp.as_str()) { 0 } else if parts.next().is_some_and(|version| !version.is_empty()) { FOUND_KEPT } else { MISS_KEPT };
        now().saturating_sub(read) < kept
    };
    let fresh = fresh || shimmed(program);
    let (read, text) = keep(file.as_deref(), fresh, LIMIT + Duration::from_secs(8), young, |_| match ask() {
        Ok(version) => format!("{stamp}\t{version}\t"),
        Err(why) => format!("{stamp}\t\t{}", why.replace(['\t', '\n'], " ")),
    });
    let mut parts = text.splitn(3, '\t').skip(1);
    let (version, why) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    (read, if version.is_empty() { Err(why.to_owned()) } else { Ok(version.to_owned()) })
}

/// What `command --version` tells, `name` run in a folder of its own made
/// in `parent`: the first version in what it printed, where it ended well
/// within `limit`.
pub fn version_of(mut command: std::process::Command, name: &str, parent: &Path, limit: Duration) -> Result<String, String> {
    use crate::usage::{Problem, Run, Stop};
    command.arg("--version");
    let mut run = match Run::start(command, parent, false) {
        Ok(run) => run.most(MOST),
        Err(Problem::NotInstalled) => return Err(format!("{name} is not there.")),
        Err(problem) => return Err(format!("{name} --version: {}", problem.words())),
    };
    match run.end(Instant::now() + limit) {
        Ok((out, Some(0))) => scan(&format!("{out}\n{}", run.errors())).map(str::to_owned).ok_or_else(|| format!("{name} --version told no version.")),
        Ok((_, Some(code))) => Err(format!("{name} --version ended with exit {code}.")),
        Ok((_, None)) => Err(format!("{name} --version was stopped.")),
        Err(Stop::Late) => Err(format!("{name} --version did not answer within {} seconds.", limit.as_secs())),
        Err(Stop::Much) => Err(format!("{name} --version said too much.")),
        Err(Stop::Ended) => Err(format!("{name} --version ended without an answer.")),
    }
}

/// The channel Claude Code updates on, as `settings.json` in `folder` says
/// it: that one word, nothing else of the file.
pub fn channel(folder: &Path) -> &'static str {
    let said = crate::sys::small_text(&folder.join("settings.json"), 1 << 20).and_then(|text| J::parse_agent(&text)).is_some_and(|settings| settings.str("autoUpdatesChannel") == Some("stable"));
    if said { "stable" } else { "latest" }
}

/// This computer as Antigravity's manifests name it: `darwin_arm64`,
/// `linux_amd64_musl`.
fn system() -> String {
    let os = if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        other => other,
    };
    let musl = cfg!(target_os = "linux") && Path::new(if arch == "arm64" { "/lib/libc.musl-aarch64.so.1" } else { "/lib/libc.musl-x86_64.so.1" }).exists();
    format!("{os}_{arch}{}", if musl { "_musl" } else { "" })
}

/// Where a reading is made, and what it may do.
pub struct Places<'a> {
    /// Where readings are kept; none to ask each time.
    pub kept: Option<&'a Path>,
    /// Where a program is run, in a folder of its own.
    pub runs_in: &'a Path,
    /// The home folder.
    pub home: Option<&'a Path>,
    /// Whether the network may be asked for newer versions.
    pub checks: bool,
    /// What stands in for the network, in tests.
    pub stand_in: Option<&'a str>,
}

/// The version of `profile`'s agent, as `runs` tells what runs it here.
/// Blocks for seconds: never on a thread that draws or serves.
pub fn read(profile: &str, runs: &crate::usage::Runs, places: &Places, fresh: bool) -> Reading {
    let missing = |why: String| Reading { profile: profile.to_owned(), program: runs.program.clone(), installed: None, newest: None, state: State::Missing, way: None, said: Some(why), busy: 0, read: now() };
    let program = PathBuf::from(&runs.program);
    if runs.program.is_empty() {
        return missing(format!("{} is not installed.", runs.agent.title()));
    }
    let Some(real) = std::fs::canonicalize(&program).ok().filter(|real| crate::sys::executable(real)) else {
        return missing(format!("{} is not there.", program.display()));
    };
    // Its own environment; but not a home of its own that is not there yet,
    // which its program might make as it starts: a look makes nothing.
    let mut env = runs.env.clone();
    if crate::profiles::kept_by(runs.agent, &env).is_some_and(|folder| !folder.is_dir()) {
        let home = crate::profiles::home_variable(runs.agent);
        env.retain(|(name, _)| name != "HOME" && Some(name.as_str()) != home);
    }
    // Antigravity would update itself as it starts.
    if runs.agent == Agent::Antigravity {
        env.push(("AGY_CLI_DISABLE_AUTO_UPDATE".to_owned(), "true".to_owned()));
    }
    let name = program.file_name().map_or_else(|| program.to_string_lossy(), |name| name.to_string_lossy()).into_owned();
    let (installed_read, installed) = installed_in(places.kept, &program, &real, fresh, || version_of(crate::usage::command(&program, &env)?, &name, places.runs_in, LIMIT));
    let version = installed.as_ref().ok().and_then(|version| Version::parse(version));
    // Claude Code's channel is in its own folder: the profile's, or else
    // its usual one.
    let channel = match runs.agent {
        Agent::Claude => {
            let usual = || std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).filter(|folder| folder.is_absolute()).or_else(|| Some(places.home?.join(".claude")));
            crate::profiles::kept_by(Agent::Claude, &runs.env).or_else(usual).map_or("latest", |folder| channel(&folder))
        }
        _ => "latest",
    };
    let system = system();
    let way = way::way(runs.agent, &program, version, &Here { home: places.home, channel, system: &system });
    // An agent published nowhere Moonship knows tells its version alone.
    let checks = places.checks && !(runs.agent.extra() && way::packages_of(runs.agent).is_empty());
    let newest = checks.then(|| newest_in(places.kept, &way.source.address(), fresh, || newest::ask(&way.source, places.stand_in)));
    let newest_version = newest.as_ref().and_then(|newest| newest.version.clone());
    let installed_version = installed.as_ref().ok().cloned();
    let state = compare(installed_version.as_deref(), newest_version.as_deref());
    let said = match (&installed, &newest) {
        (Err(why), _) => Some(why.clone()),
        (Ok(_), None) => Some("Moonship looks for no newer versions: agent-updates is off in the settings of the computer the agent is on.".to_owned()),
        (Ok(_), Some(Newest { version: None, missed, .. })) => missed.clone(),
        (Ok(installed), Some(Newest { version: Some(newest), .. })) if state == State::Unknown => Some(format!("Moonship cannot compare {installed} with {newest}.")),
        _ => None,
    };
    let read = newest.as_ref().map_or(installed_read, |newest| newest.read.min(installed_read));
    Reading { profile: profile.to_owned(), program: runs.program.clone(), installed: installed_version, newest: newest_version, state, way: Some(way), said, busy: 0, read }
}

/// How many Terminals here run `program` as `agent` and work or wait just
/// now: by the program each one's profile runs, or the agent's own where
/// it was started as it is installed, also by typing its name in a shell.
fn busy(agent: Agent, program: &str) -> usize {
    let Ok(live) = crate::directory::live() else { return 0 };
    let at_work: Vec<u32> = live.iter().filter(|e| matches!(e.status.as_str(), "working" | "blocked") && Agent::offered(&e.app) == Some(agent)).map(|e| e.terminal).collect();
    if at_work.is_empty() || program.is_empty() {
        return 0;
    }
    use crate::wire::{Reply, Request};
    let profiles = match crate::cli::ask_running(&Request::Layout) {
        Ok(Some(Reply::Sidebar(sidebar))) => sidebar.profiles,
        _ => Vec::new(),
    };
    let real = |program: &str| std::fs::canonicalize(program).unwrap_or_else(|_| PathBuf::from(program));
    let mine = real(program);
    let mut known: Vec<(String, Option<PathBuf>)> = Vec::new();
    let mut runs_mine = |profile: String| {
        if let Some((_, runs)) = known.iter().find(|(known, _)| *known == profile) {
            return runs.as_ref() == Some(&mine);
        }
        let runs = crate::usage::runs(&profile).ok().filter(|runs| !runs.program.is_empty()).map(|runs| real(&runs.program));
        let same = runs.as_ref() == Some(&mine);
        known.push((profile, runs));
        same
    };
    at_work.into_iter().filter(|id| runs_mine(profiles.iter().find(|(terminal, _)| terminal == id).map_or_else(|| agent.name().to_owned(), |(_, profile)| profile.clone()))).count()
}

/// The folder what agents' programs told is kept in for a while, this
/// user's alone: none where it cannot be.
pub(crate) fn kept(runtime: &crate::runtime::Runtime) -> Option<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let folder = runtime.dir.join("versions");
    runtime.ensure_private().and_then(|()| std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)).ok().map(|()| folder)
}

/// The version of `profile`'s agent on this computer, or of its Moonship, as
/// `Reading::json` writes it. What was read is told again while it holds,
/// unless `fresh`. Blocks for seconds, as `read`.
pub fn of(profile: &str, fresh: bool) -> Result<String, String> {
    if profile == crate::updates::own::NAME {
        return Ok(crate::updates::own::reading(fresh));
    }
    let runs = crate::usage::runs(profile)?;
    let runtime = crate::runtime::Runtime::locate();
    let kept = kept(&runtime);
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
    let stand_in = std::env::var(newest::STAND_IN).ok().filter(|folder| folder.starts_with('/'));
    let places = Places { kept: kept.as_deref(), runs_in: &runtime.dir, home: home.as_deref(), checks: crate::settings::current().agent_updates != crate::app::updater::Mode::Off, stand_in: stand_in.as_deref() };
    let mut reading = read(profile, &runs, &places, fresh);
    reading.busy = busy(runs.agent, &reading.program);
    Ok(reading.json())
}

/// What a person types to be told the versions.
pub(crate) const USAGE: &str = "moonship agents versions [--json] [--fresh] [PROFILE…]\nmoonship agents update PROFILE… [--anyway]\nmoonship agents update --all [--anyway] [--everywhere]\n\nAdd --on COMPUTER before them for another computer. --everywhere updates this computer and every connected one. An agent at work is waited for, unless --anyway.";

/// What an earlier Moonship on another computer is told it cannot.
const OLDER: &str = "The Moonship on that computer is older and tells no versions of its agents: update it.";

/// What is told where the Core here is of before 0.26, in the words of
/// the other commands it cannot do.
pub(crate) const OLDER_CORE: &str = "The Core is an older version, which cannot update agents: run moonship handoff first.";

/// The profiles of the computer chosen, each with how a person calls it:
/// this one's by its file, another's as it tells them, once it tells that
/// it can tell their versions; and whether its Core keeps their updates.
pub(crate) fn profiles(remote: bool) -> Result<(Vec<(String, String)>, bool), String> {
    use crate::wire::{Reply, Request};
    if !remote {
        let profiles = crate::profiles::read();
        let earlier = matches!(crate::cli::ask_running(&Request::Updates(vec!["list".into()])), Ok(Some(Reply::Failed { reason })) if reason == "malformed request");
        return Ok((profiles.offered(&crate::profiles::installed()).iter().map(|profile| (profile.id(), profile.title())).collect(), !earlier));
    }
    let told = match crate::profiles::told_by_the_core(&Request::Profiles { words: Vec::new() }) {
        Ok(told) => told.ok_or("That computer did not answer.")?,
        Err(why) if why == crate::profiles::OLDER => return Err(OLDER.into()),
        Err(why) => return Err(why),
    };
    let told = J::parse(&told).ok_or("That computer did not answer.")?;
    if !told.flag(crate::profiles::VERSIONS) {
        return Err(OLDER.into());
    }
    let keeps = told.flag(crate::updates::FLAG);
    Ok((told.arr("profiles").iter().filter_map(|profile| Some((profile.str("id")?.to_owned(), profile.str("title")?.to_owned()))).collect(), keeps))
}

/// The profiles `names` name, each with its title: every one of the
/// computer's where none is named.
pub(crate) fn named(names: &[&str], all: &[(String, String)]) -> Result<Vec<(String, String)>, String> {
    if names.is_empty() {
        return Ok(all.to_vec());
    }
    let mut wanted: Vec<(String, String)> = Vec::new();
    for name in names {
        let id = match Agent::offered(name) {
            Some(agent) => agent.name().to_owned(),
            None if name.contains('@') && crate::profiles::named(name).is_some() => (*name).to_owned(),
            None => return Err(format!("no agent called {name}: claude, codex, agy, opencode, pi")),
        };
        if !wanted.iter().any(|(had, _)| *had == id) {
            let title = all.iter().find(|(known, _)| *known == id).map(|(_, title)| title.clone());
            let title = title.or_else(|| Agent::offered(&id).map(|agent| agent.title().to_owned())).unwrap_or_else(|| id.clone());
            wanted.push((id, title));
        }
    }
    Ok(wanted)
}

/// What each of `wanted` reads on the computer chosen, each on a thread of
/// its own: as JSON, with why where it could not be read.
pub(crate) fn asked(wanted: &[(String, String)], remote: bool, fresh: bool) -> Vec<String> {
    use crate::wire::Request;
    let ask = |id: &str| {
        let told = if remote {
            match crate::profiles::told_by_the_core(&Request::Versions { profile: id.to_owned(), fresh }) {
                Ok(told) => told.ok_or_else(|| "That computer did not answer.".to_owned()),
                Err(why) if why == crate::profiles::OLDER => Err(OLDER.to_owned()),
                Err(why) => Err(why),
            }
        } else {
            of(id, fresh)
        };
        told.unwrap_or_else(|why| Reading::failed(id, why).json())
    };
    std::thread::scope(|scope| {
        let asked: Vec<_> = wanted.iter().map(|(id, _)| scope.spawn(|| ask(id))).collect();
        asked.into_iter().zip(wanted).map(|(asked, (id, _))| asked.join().unwrap_or_else(|_| Reading::failed(id, "Moonship failed while it asked.".into()).json())).collect()
    })
}

/// What a person reads of a profile's answer: what is installed, the newest
/// or what is in the way, and the command that would bring it.
fn row(told: &J) -> [String; 3] {
    let said = || told.str("said").unwrap_or("Moonship could not tell the newest version.").to_owned();
    let installed = told.str("installed").unwrap_or_default().to_owned();
    let state = told.str("state").unwrap_or_default();
    let newest = match state {
        "current" => "current".to_owned(),
        "behind" => told.str("newest").unwrap_or_default().to_owned(),
        "missing" => return ["not installed".to_owned(), String::new(), String::new()],
        _ => said(),
    };
    let command = match (told.str("command").unwrap_or_default(), told.str("method").unwrap_or_default()) {
        _ if !matches!(state, "behind" | "unknown") => String::new(),
        ("", "") => String::new(),
        ("", "app") => "its app updates it".to_owned(),
        ("", "nix") => "Nix updates it".to_owned(),
        ("", _) => "update it the way it was installed".to_owned(),
        (command, _) if told.flag("runs") => command.to_owned(),
        (command, _) => format!("{command}  (yours to run)"),
    };
    [installed, newest, command]
}

/// `moonship agents versions [--json] [--fresh] [PROFILE…]`: of the
/// profiles named, or every one of the computer's, the version installed,
/// the newest and the command that brings it; as a table, or a line of
/// JSON each.
pub fn run(args: &[&str]) -> Result<(), String> {
    let (json, fresh) = (args.contains(&"--json"), args.contains(&"--fresh"));
    let names: Vec<&str> = args.iter().filter(|arg| !matches!(**arg, "--json" | "--fresh")).copied().collect();
    if names.iter().any(|name| name.starts_with('-')) {
        return Err(USAGE.into());
    }
    let remote = crate::bridge::selected().is_some();
    let wanted = named(&names, &profiles(remote)?.0)?;
    let answers = asked(&wanted, remote, fresh);
    if json {
        for answer in &answers {
            println!("{answer}");
        }
        return Ok(());
    }
    let rows: Vec<[String; 4]> = wanted.iter().zip(&answers).map(|((_, title), told)| {
        let [installed, newest, command] = J::parse(told).as_ref().map_or_else(|| ["said nothing Moonship reads".to_owned(), String::new(), String::new()], row);
        [title.clone(), installed, newest, command]
    }).collect();
    let width = |at: usize| rows.iter().map(|row| row[at].chars().count()).max().unwrap_or(0);
    let widths = [width(0), width(1), width(2)];
    for row in &rows {
        let line = format!("{:w0$}  {:w1$}  {:w2$}  {}", row[0], row[1], row[2], row[3], w0 = widths[0], w1 = widths[1], w2 = widths[2]);
        println!("{}", line.trim_end());
    }
    Ok(())
}

/// The profiles of this computer, each with its title.
fn titles() -> Vec<(String, String)> {
    crate::profiles::read().offered(&crate::agents::OFFERED).iter().map(|profile| (profile.id(), profile.title())).collect()
}

/// "Codex", "Codex and Pi", "Claude Code, Codex and Pi".
pub fn and(titles: &[String]) -> String {
    match titles {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The word that asks a Core for a Terminal that updates the agents of
/// `profiles`, one after another: `update:codex,pi@work`.
pub const UPDATE: &str = "update:";

/// The title an update's Terminal takes once its updates ended, while it
/// waits for Return: its name stays what the person sees.
pub const ENDED: &str = "Update ended";

/// What a Core runs for `update:codex,pi`, its own program `exe` updating
/// those profiles' agents in a Terminal the person sees, and the
/// Terminal's name: "Update Codex and Pi". None for any other start.
pub fn program_of(exe: &str, argv: &[String]) -> Option<Result<(Vec<String>, String), String>> {
    let [word] = argv else { return None };
    let ids = word.strip_prefix(UPDATE)?;
    // What stands in for the network, in tests, goes on as words of its
    // command: no variable of Moonship's goes into a Terminal.
    let releases = std::env::var(newest::STAND_IN).ok().filter(|folder| folder.starts_with('/'));
    Some(updating(exe, ids, &titles(), releases.as_deref()))
}

/// The same of `ids`, the profiles `known` of this computer with their titles.
fn updating(exe: &str, ids: &str, known: &[(String, String)], releases: Option<&str>) -> Result<(Vec<String>, String), String> {
    if ids.is_empty() {
        return Err("Name the profiles whose agents to update.".into());
    }
    let mut named = Vec::new();
    for id in ids.split(',') {
        match known.iter().find(|(known, _)| known == id) {
            Some((_, title)) => named.push(title.clone()),
            None => return Err(format!("There is no profile called {id} on this computer.")),
        }
    }
    let releases = releases.into_iter().flat_map(|folder| ["--releases", folder]);
    let argv = [exe, "agents", "update", "--here"].into_iter().chain(releases).chain(["--"]).map(str::to_owned).chain(ids.split(',').map(str::to_owned)).collect();
    Ok((argv, format!("Update {}", and(&named))))
}

/// What a person is told of a reading that Moonship will not update, or
/// none where it would.
pub(crate) fn not_updated(title: &str, told: &J) -> Option<String> {
    let installed = told.str("installed").unwrap_or_default();
    let command = told.str("command").unwrap_or_default();
    match told.str("state").unwrap_or_default() {
        "missing" => Some(format!("{title} is not installed.")),
        "current" => Some(format!("{title} is current: {installed}.")),
        _ if command.is_empty() => Some(match told.str("method").unwrap_or_default() {
            "app" => format!("{title} is updated by its app."),
            "nix" => format!("{title} is updated by Nix."),
            _ if told.str("program").is_none() => told.str("said").map_or_else(|| format!("{title} could not be read."), str::to_owned),
            _ => format!("Moonship has no command that updates {title}: update it the way it was installed."),
        }),
        _ if !told.flag("runs") => Some(format!("{title} is updated with `{command}`, which Moonship leaves to you: run it in a Terminal.")),
        _ => None,
    }
}

/// `moonship agents update`: what a person types, and what runs in the
/// Terminal of an update.
pub fn update(args: &[&str]) -> Result<(), String> {
    let Some(rest) = args.strip_prefix(&["--here"]) else { return crate::updates::command::run(args) };
    let (runner, rest) = Runner::of(rest);
    let (releases, rest) = match rest {
        ["--releases", folder, rest @ ..] => (Some(*folder), rest),
        rest => (None, rest),
    };
    here(&runner, rest.strip_prefix(&["--"]).unwrap_or(rest), releases);
    Ok(())
}

/// The same on another computer whose Moonship is of before 0.42.2, of the
/// profiles `names` or of all that are behind: in a Terminal that opens
/// there, where agents at work are told of and not waited for. Prints what
/// it started, or why not.
pub(crate) fn update_there(names: &[&str], anyway: bool, known: &[(String, String)]) -> Result<(), String> {
    use crate::wire::{Reply, Request};
    let all = names.is_empty();
    let place = crate::bridge::selected().map_or_else(|| "this computer".to_owned(), |computer| computer.name.clone());
    let wanted = named(names, known)?;
    let answers = asked(&wanted, true, false);
    // Each to update: its profile, title, program and agents at work.
    let mut chosen: Vec<(String, String, String, usize)> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for ((id, title), told) in wanted.iter().zip(&answers) {
        let Some(told) = J::parse(told) else {
            refused.push(format!("{title}: that computer said nothing Moonship reads."));
            continue;
        };
        let why = not_updated(title, &told);
        if all {
            if why.is_some() || told.str("state") != Some("behind") {
                continue;
            }
        } else if let Some(why) = why {
            refused.push(why);
            continue;
        }
        // Two profiles that run one program update it once.
        let program = told.str("program").unwrap_or_default().to_owned();
        if !chosen.iter().any(|(_, _, known, _)| *known == program) {
            chosen.push((id.clone(), title.clone(), program, told.num("busy").map_or(0, |busy| busy as usize)));
        }
    }
    if !anyway {
        chosen.retain(|(id, _, _, busy)| {
            let agent = crate::profiles::named(id).map_or("", |(agent, _)| agent.title());
            match busy {
                0 => true,
                1 => {
                    refused.push(format!("1 {agent} agent is at work on {place}: add --anyway to update while it runs."));
                    false
                }
                n => {
                    refused.push(format!("{n} {agent} agents are at work on {place}: add --anyway to update while they run."));
                    false
                }
            }
        });
    }
    if all && chosen.is_empty() && refused.is_empty() {
        println!("Every agent on {place} that Moonship can update is current.");
        return Ok(());
    }
    if !chosen.is_empty() {
        let ids: Vec<&str> = chosen.iter().map(|(id, ..)| id.as_str()).collect();
        let titles: Vec<String> = chosen.iter().map(|(_, title, ..)| title.clone()).collect();
        // Where its own Terminals start.
        match crate::cli::ask(&Request::Open { argv: vec![format!("{UPDATE}{}", ids.join(","))], cwd: String::new(), env: Vec::new() }) {
            Ok(Reply::Opened { id }) => println!("Updating {} in terminal {id} on {place}.", and(&titles)),
            Ok(Reply::Failed { reason }) => refused.push(reason),
            Ok(_) => refused.push("The Core did not open a Terminal.".into()),
            Err(e) => refused.push(e.to_string()),
        }
    }
    match refused.is_empty() {
        true => Ok(()),
        false => Err(refused.join("\n")),
    }
}

/// What the Core runs in a Terminal nobody sees to update the agent of
/// `profile`, number `id` of the updates it keeps.
pub fn aside(exe: &str, id: u32, profile: &str) -> Vec<String> {
    let mut words: Vec<String> = [exe, "agents", "update", "--here", "--entry"].map(str::to_owned).to_vec();
    words.push(id.to_string());
    if let Some(folder) = std::env::var(newest::STAND_IN).ok().filter(|folder| folder.starts_with('/')) {
        words.extend(["--releases".to_owned(), folder]);
    }
    words.extend(["--".to_owned(), profile.to_owned()]);
    words
}

/// In the Terminal opened for them: updates the agents of `ids` one after
/// another, each command shown before it runs, with the Terminal's input
/// and output, so that what it asks is the person's to answer; tells after
/// each what version is there now. One the Core keeps is told to it.
fn here(runner: &Runner, ids: &[&str], releases: Option<&str>) {
    let titles = titles();
    let mut came = Err(String::new());
    for (at, id) in ids.iter().enumerate() {
        if at > 0 {
            println!();
        }
        let title = titles.iter().find(|(known, _)| known == id).map_or_else(|| (*id).to_owned(), |(_, title)| title.clone());
        came = update_here(runner, id, &title, releases);
        match &came {
            Ok(came) if came.same => println!("{title} is current: {}.", came.now),
            Ok(came) => println!("{title} is now {}.", came.now),
            Err(why) => println!("{}.", why.trim_end_matches('.')),
        }
    }
    runner.ended(came, ENDED);
}

/// Runs the update of one profile's agent here, and tells how it ended.
fn update_here(runner: &Runner, id: &str, title: &str, releases: Option<&str>) -> Result<Came, String> {
    let runs = crate::usage::runs(id)?;
    let runtime = crate::runtime::Runtime::locate();
    let kept = kept(&runtime);
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
    let stand_in = releases.filter(|folder| folder.starts_with('/'));
    let places = Places { kept: kept.as_deref(), runs_in: &runtime.dir, home: home.as_deref(), checks: crate::settings::current().agent_updates != crate::app::updater::Mode::Off, stand_in };
    let before = read(id, &runs, &places, false);
    let told = J::parse(&before.json()).unwrap_or_else(J::obj);
    if let (true, State::Current, Some(now)) = (runner.kept(), before.state, &before.installed) {
        return Ok(Came { now: now.clone(), same: true });
    }
    let named = |way: &&Way| way.runs && way.words.first().is_some_and(|first| Path::new(first).is_absolute());
    let way = before.way.as_ref().filter(named).ok_or_else(|| not_updated(title, &told).unwrap_or_else(|| format!("Moonship does not update {title}.")))?;
    runner.brings(before.installed.as_deref().unwrap_or_default(), before.newest.as_deref().unwrap_or_default());
    let shown: Vec<String> = way.env.iter().map(|(name, value)| format!("{name}={}", crate::profiles::join(std::slice::from_ref(value)))).collect();
    println!("Updating {title}{}:", before.installed.as_ref().map_or_else(String::new, |installed| format!(" from {installed}")));
    println!("{}", [shown.join(" "), way.command()].join(" ").trim_start());
    // The profile's environment, as its agent starts with it, and the home
    // of the install its updater installs into.
    let mut env = runs.env.clone();
    env.extend(way.env.iter().cloned());
    let mut command = crate::usage::command(Path::new(&way.words[0]), &env)?;
    if runs.agent == Agent::Codex {
        crate::codex::start::shared(&mut command, &std::env::current_dir().unwrap_or_default());
    }
    command.args(&way.words[1..]);
    let status = runner.run(&mut command).map_err(|e| format!("{} could not be started: {e}", way.words[0]))?;
    if !status.success() {
        use std::os::unix::process::ExitStatusExt;
        let line = match (status.code(), status.signal()) {
            (Some(code), _) => format!("The update did not finish (exit {code})."),
            (None, Some(signal)) => format!("The update did not finish (stopped by signal {signal})."),
            _ => "The update did not finish.".to_owned(),
        };
        if !runner.kept() {
            return Err(line);
        }
        println!("{line}");
        return Err(runner.reason(status, &line));
    }
    let after = read(id, &runs, &places, true);
    match (&before.installed, &after.installed) {
        (_, None) => Err(after.said.unwrap_or_else(|| format!("Moonship could not read the version of {title}."))),
        (Some(was), Some(now)) if was == now => Err(format!("{title} is still {now}.")),
        (_, Some(now)) => Ok(Came { now: now.clone(), same: false }),
    }
}

#[cfg(test)]
mod tests;
