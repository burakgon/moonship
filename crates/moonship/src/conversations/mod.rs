//! The conversations each agent keeps on this computer, closed or not, as
//! that agent writes them down in its own folder, and the chats had here with
//! the agents whose own records are not read (`journals`): read, never
//! written, and nothing of them kept by Moonship but, for as long as the
//! reading process lives, what it read of each file, so that a list asked for
//! again reads only what changed. A further agent is one more entry of
//! `AGENTS`.
pub(crate) mod antigravity;
pub(crate) mod claude;
mod codex;
pub mod deleting;
mod journals;
pub mod look;
pub mod moved;
mod opencode;
mod pi;
pub mod said;

use crate::agents::same;
use crate::chat::js::J;
use crate::json::quoted;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// How many of each agent are read, the newest, and how many are told.
pub const MOST: usize = 400;

/// How long a title is, in characters.
const TITLE: usize = 120;

/// How far a file is looked through for where its conversation works and the
/// first words in it, where neither its beginning nor its end says them: as
/// much as one message to a model may have, whose pictures are in it.
const FAR: u64 = 32 << 20;

/// A conversation that can be resumed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    /// As `chatAgents` names it: `claude`, `codex`, `pi`, `opencode`,
    /// `antigravity`, or one whose chats had here are told from their
    /// journals.
    pub agent: &'static str,
    /// What its agent calls it; of a chat known from its journal alone, the
    /// chat's own ([`Conversation::only_here`]).
    pub id: String,
    /// The person's own words, one line.
    pub title: String,
    /// Where it works: its agent finds it only there.
    pub folder: String,
    /// The branch that folder was on then, where its agent writes it down:
    /// the last Claude Code told, the one Codex began on.
    pub branch: String,
    /// When it was last used, in milliseconds since 1970.
    pub used: u64,
    /// A live process holds it: an agent's program, wherever that runs.
    pub running: bool,
    /// The profile whose folder keeps it, where that is not its agent's
    /// usual one: it is found, and goes on, through that profile alone.
    pub profile: String,
    /// The file or the database its agent keeps what was said in it in:
    /// empty where none is read.
    pub file: PathBuf,
    /// Moonship's own journal of it, where it was a chat here and its agent
    /// writes down less than that.
    pub journal: Option<PathBuf>,
}

/// A folder a profile has an agent keep its own in, conversations among it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elsewhere {
    /// The profile's id, as `claude@work`.
    pub profile: String,
    /// The agent, as `chatAgents` names it.
    pub agent: String,
    pub folder: PathBuf,
}

/// An agent, a folder it keeps conversations in, and the profile that
/// folder is of: none for the agent's usual one.
type Place = (&'static Agent, Option<PathBuf>, String);

/// Every folder conversations are read from: each agent's usual one, then
/// those of `others`, a folder once whatever it is called.
fn places(others: &[Elsewhere]) -> Vec<Place> {
    let usual = AGENTS.iter().map(|agent| (agent, usual(agent), String::new())).collect();
    with_others(usual, others)
}

/// The variables that say where an agent keeps its own.
const SAY_WHERE: [&str; 4] = ["HOME", "CLAUDE_CONFIG_DIR", "CODEX_HOME", "PI_CODING_AGENT_DIR"];

/// The folder `agent` keeps its own in where no profile gives it another. What
/// a command finds in the Terminal of one is that account's alone: its own are
/// in a folder of `others`, and go on through it. None as well where the login
/// shell would have to say it and does not: that one is not the usual one.
fn usual(agent: &Agent) -> Option<PathBuf> {
    let given = std::env::var(crate::profiles::KEEP).unwrap_or_default();
    let given = |name: &str| given.split(',').any(|given| given == name);
    let own = crate::agents::Agent::offered(agent.name).filter(|_| SAY_WHERE.iter().any(|name| given(name)));
    let shell = own.map(|_| crate::agents::environment::shell()).transpose().ok()?;
    let variable = |name: &&str| {
        let has = std::env::var_os(name);
        // A shell that says nothing of it hands on what this one has.
        let value = if given(name) { shell?.variable(name).filter(|said| has.as_ref() != Some(said)) } else { has };
        Some(((*name).to_owned(), value?.into_string().ok()?))
    };
    own.and_then(|own| crate::profiles::kept_by(own, &SAY_WHERE.iter().filter_map(variable).collect::<Vec<_>>())).or_else(agent.home)
}

fn with_others(mut places: Vec<Place>, others: &[Elsewhere]) -> Vec<Place> {
    for other in others {
        let Some(agent) = agent(&other.agent) else { continue };
        if !places.iter().any(|(of, known, _)| of.name == agent.name && known.as_deref().is_some_and(|known| same(known, &other.folder))) {
            places.push((agent, Some(other.folder.clone()), other.profile.clone()));
        }
    }
    places
}

/// An agent whose conversations are found: where it keeps them, how they
/// are read, and how one that a live process holds is known.
struct Agent {
    name: &'static str,
    title: &'static str,
    /// Its program, as `directory::program` finds it.
    program: &'static str,
    home: fn() -> Option<PathBuf>,
    /// Its newest, at most `MOST`, or only the one with that id.
    read: fn(&Path, &mut Memo, Option<&str>) -> Vec<Conversation>,
    /// Which of `ids` a live process holds, by what is `held` open.
    running: fn(&Path, &Held) -> HashSet<String>,
    /// The folders whose files a live process holds open to say so.
    locks: fn(&Path) -> Option<PathBuf>,
}

const AGENTS: [Agent; 5] = [
    Agent { name: "claude", title: "Claude Code", program: "claude", home: crate::claude::home, read: claude::read, running: claude::running, locks: |_| None },
    Agent { name: "codex", title: "Codex", program: "codex", home: codex::home, read: codex::read, running: codex::running, locks: codex::locks },
    Agent { name: "pi", title: "Pi", program: "pi", home: pi::home, read: pi::read, running: pi::running, locks: |_| None },
    Agent { name: "opencode", title: "OpenCode", program: "opencode", home: opencode::home, read: opencode::read, running: opencode::running, locks: |_| None },
    Agent { name: "antigravity", title: "Antigravity", program: crate::directory::ANTIGRAVITY, home: antigravity::home, read: antigravity::read, running: antigravity::running, locks: antigravity::locks },
];

fn agent(name: &str) -> Option<&'static Agent> {
    AGENTS.iter().find(|agent| agent.name == name)
}

/// The agent of that name, as it is kept: one whose own records are read,
/// or whose chats here are.
pub fn named(name: &str) -> Option<&'static str> {
    self::agent(name).map(|agent| agent.name).or_else(|| journals::told(name))
}

/// Whether `id` can be a conversation of `agent` that is told here: one its
/// own records have, or a chat.
pub fn can_be(agent: &str, id: &str) -> bool {
    self::agent(agent).is_some() || crate::chat::journal::valid(id) && journals::told(agent).is_some()
}

/// Whether a chat here with `agent` tells more of it than that agent's own
/// records do, where it has any that are read.
pub fn told_by_chats(agent: &str) -> bool {
    journals::told(agent).is_some()
}

/// The agents whose conversations are looked through here, as an answer
/// tells them: who reads it says by them what was searched, and what was
/// not. One whose records need a program that is not here says which
/// (`needs`), one whose records cannot be read is not named, and of one
/// that is a chat alone, told where it is installed, only `chats` had here
/// are looked through. `unread` are those of whom something was there and
/// could not be read: [`unread_told`] says so.
pub fn looked_through(others: &[Elsewhere], unread: &Unread) -> J {
    let places = places(others);
    let mut told = Vec::new();
    for agent in &AGENTS {
        let mut one = J::obj().with("name", agent.name).with("title", agent.title);
        if agent.name == "opencode" {
            let homes = places.iter().filter(|(of, ..)| of.name == agent.name).filter_map(|(_, home, _)| home.as_deref());
            let reads: Vec<opencode::Reads> = homes.map(opencode::reads).collect();
            match reads.iter().find_map(|reads| if let opencode::Reads::Needs(program) = reads { Some(*program) } else { None }) {
                Some(program) => one.set("needs", program),
                None if !reads.contains(&opencode::Reads::Yes) => continue,
                None => {}
            }
        }
        if !unread.contains_key(agent.name) || one.get("needs").is_some() {
            told.push(one);
        }
    }
    told.extend(crate::chat::agents().into_iter().filter_map(|agent| Some(J::obj().with("name", agent).with("title", journals::title(agent)?).with("chats", true))));
    J::Arr(told)
}

/// Those of whom something was there and could not be read, each with why: by
/// their names, and by none the chats that were had here.
pub type Unread = BTreeMap<&'static str, String>;

/// The same as an answer tells it, `,"unread":[…]`, where there are any. One
/// that needs a program to be read says that in `looked_through`.
pub fn unread_told(unread: &Unread, looked_through: &J) -> String {
    let needs = |name: &str| looked_through.as_arr().iter().any(|agent| agent.str("name") == Some(name) && agent.get("needs").is_some());
    let one = |name: &str| if name.is_empty() { J::obj().with("chats", true) } else { J::obj().with("name", name).with("title", title(name)) };
    let told: Vec<J> = unread.keys().filter(|name| !needs(name)).map(|name| one(name)).collect();
    if told.is_empty() { String::new() } else { format!(r#","unread":{}"#, J::Arr(told).text()) }
}

/// What an agent is called, by the name `chatAgents` gives it.
pub fn title(agent: &str) -> &'static str {
    self::agent(agent).map(|agent| agent.title).or_else(|| journals::title(agent)).unwrap_or_default()
}

/// What an agent's file says of its conversation: where it works, what it is
/// called and the branch it was on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Told {
    folder: String,
    title: String,
    branch: String,
}

/// What one of `agent` is called that says nothing of itself as far as it was
/// looked through.
fn nameless(agent: &str) -> String {
    format!("A conversation with {}", title(agent))
}

/// What was read of each file, by its path, while its length and
/// modification time stay the same: what it says of its conversation, or of
/// a journal what its head tells of its chat and the first words in it; or that
/// it is none to offer. What could not be read is asked for again the next time.
#[derive(Default)]
pub struct Memo {
    files: Kept<Told>,
    chats: Kept<journals::Chat>,
    firsts: Kept<String>,
    /// What could not be read the last time.
    unread: Unread,
}

/// Each file's length and modification time when it was read, and what was
/// read of it.
struct Kept<T> {
    kept: HashMap<PathBuf, (u64, SystemTime, Option<T>)>,
    /// Those asked of since the list was begun anew.
    asked: HashSet<PathBuf>,
}

impl<T> Default for Kept<T> {
    fn default() -> Self {
        Kept { kept: HashMap::new(), asked: HashSet::new() }
    }
}

impl Memo {
    /// What `read` makes of the file at `path` of `agent`'s.
    fn of(&mut self, agent: &'static str, path: &Path, read: impl FnOnce(u64) -> io::Result<Option<Told>>) -> Option<Told> {
        let read = self.files.of(path, read);
        self.had(agent, read).flatten()
    }

    /// The same of the journal at `path` of a chat that was had here: what its
    /// head tells.
    fn chat(&mut self, path: &Path) -> Option<journals::Chat> {
        let read = self.head(path);
        self.had("", read).flatten()
    }

    fn head(&mut self, path: &Path) -> io::Result<Option<journals::Chat>> {
        self.chats.of(path, |_| journals::read(path))
    }

    /// And the first words in it, where anything was said.
    fn first(&mut self, path: &Path) -> Option<String> {
        let read = self.firsts.of(path, |_| journals::first(path));
        self.had("", read).flatten()
    }

    /// What was read of `agent`'s: nothing where it is not there, or went
    /// meanwhile. Where it is there and could not be read, that is noted.
    fn had<T>(&mut self, agent: &'static str, read: io::Result<T>) -> Option<T> {
        read.map_err(|e| {
            if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) {
                self.unread.insert(agent, crate::store::words(&e));
            }
        })
        .ok()
    }

    /// What lies in the folder `path` of `agent`'s.
    fn within(&mut self, agent: &'static str, path: &Path) -> Vec<std::fs::DirEntry> {
        let all = std::fs::read_dir(path).and_then(Iterator::collect);
        self.had(agent, all).unwrap_or_default()
    }

    fn end(&mut self) {
        self.files.end();
        self.chats.end();
        self.firsts.end();
    }
}

impl<T: Clone> Kept<T> {
    /// What `read` makes of the file at `path`, read again only if it
    /// changed, or could not be read before.
    fn of(&mut self, path: &Path, read: impl FnOnce(u64) -> io::Result<Option<T>>) -> io::Result<Option<T>> {
        let meta = std::fs::metadata(path)?;
        if !meta.is_file() {
            return Ok(None);
        }
        let (len, modified) = (meta.len(), meta.modified()?);
        self.asked.insert(path.to_owned());
        if let Some((was, at, found)) = self.kept.get(path)
            && *was == len
            && *at == modified
        {
            return Ok(found.clone());
        }
        let found = read(len)?;
        self.kept.insert(path.to_owned(), (len, modified, found.clone()));
        Ok(found)
    }

    /// Forgets the files not asked of since `begin`: gone, or too old to
    /// be among those read.
    fn end(&mut self) {
        let asked = std::mem::take(&mut self.asked);
        self.kept.retain(|path, _| asked.contains(path));
    }
}

/// The open files of every live process that are in one of the agents'
/// folders of locks, with the process that holds each.
pub struct Held(Vec<(crate::sys::Pid, PathBuf)>);

impl Held {
    /// One look at the open files of every process, only where there is a
    /// folder of locks to look for.
    fn look(folders: &[PathBuf]) -> Held {
        let folders: Vec<PathBuf> = folders.iter().filter_map(|folder| folder.canonicalize().ok()).collect();
        if folders.is_empty() {
            return Held(Vec::new());
        }
        let own = std::process::id() as crate::sys::Pid;
        let processes = crate::sys::processes().into_iter().filter(|&pid| pid != own);
        let held = processes.flat_map(|pid| crate::sys::open_files(pid).into_iter().map(move |path| (pid, path)));
        Held(held.filter(|(_, path)| path.parent().is_some_and(|parent| folders.iter().any(|folder| folder == parent))).collect())
    }

    /// The conversations whose locks in `folder` are held, each with its
    /// holder.
    fn in_folder(&self, folder: &Path) -> impl Iterator<Item = (&str, crate::sys::Pid)> {
        let folder = folder.canonicalize().ok();
        self.0.iter().filter(move |(_, path)| folder.as_deref().is_some_and(|folder| path.parent() == Some(folder))).filter_map(|(pid, path)| {
            let id = path.file_name()?.to_str()?.strip_suffix(".lock")?;
            crate::resume::uuid(id).then_some((id, *pid))
        })
    }
}

/// The memo of this process: a window's, or the Bridge's that serves
/// another computer, lives on.
fn memo() -> std::sync::MutexGuard<'static, Memo> {
    static MEMO: std::sync::OnceLock<std::sync::Mutex<Memo>> = std::sync::OnceLock::new();
    MEMO.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Every agent's conversations here, newest first, at most `MOST`: those
/// whose folder is gone left out. Also those kept in `others`, the folders
/// the profiles of this computer have their agents keep their own in. And of
/// whom something could not be read now.
pub fn list(others: &[Elsewhere]) -> (Vec<Conversation>, Unread) {
    let mut memo = memo();
    let mut all = list_in(&places(others), &crate::chat::journal::folders(), &mut memo);
    once(&mut all);
    (all, memo.unread.clone())
}

/// One that was gone back in goes on as a copy up to there: it is listed once,
/// where it goes on, which is in its own account. What was said after that is
/// found by its words still ([`said::search`]). One that a program has open is
/// listed for itself.
fn once(all: &mut Vec<Conversation>) {
    let there: HashSet<(&str, String, String)> = all.iter().map(|c| (c.agent, c.profile.clone(), c.id.clone())).collect();
    all.retain(|c| c.running || crate::chat::left::goes_on(c.agent, &c.id, c.used).is_none_or(|now| !there.contains(&(c.agent, c.profile.clone(), now))));
}

/// Each folder here that an agent worked in, by its newest conversations: with
/// the agent and when it last did, in milliseconds, the newest first. Which of
/// them goes on is not looked at.
pub fn worked_in(others: &[Elsewhere]) -> Vec<(String, &'static str, u64)> {
    let all = all_in(&places(others), &crate::chat::journal::folders(), &mut memo());
    let mut seen = HashSet::new();
    all.into_iter().filter(|c| seen.insert((c.folder.clone(), c.agent))).map(|c| (c.folder, c.agent, c.used)).collect()
}

/// The same, of the agents' folders `homes` and the journals in `chats`.
fn list_in(homes: &[Place], chats: &[PathBuf], memo: &mut Memo) -> Vec<Conversation> {
    let mut all = all_in(homes, chats, memo);
    all.truncate(MOST);
    mark_running(homes, &mut all.iter_mut().collect::<Vec<_>>());
    all
}

/// All that are read of each agent, newest first, whoever runs them.
fn all_in(homes: &[Place], chats: &[PathBuf], memo: &mut Memo) -> Vec<Conversation> {
    memo.unread.clear();
    let mut all = Vec::new();
    for (agent, home, profile) in homes {
        let Some(home) = home else { continue };
        let read = (agent.read)(home, memo, None);
        all.extend(read.into_iter().map(|c| Conversation { profile: profile.clone(), ..c }));
    }
    journals::join(&mut all, chats, memo);
    moved::join(&mut all, chats);
    memo.end();
    all.retain(|c| Path::new(&c.folder).is_dir());
    all.sort_by_key(|c| std::cmp::Reverse(c.used));
    all
}

/// Says of each which a live process holds.
fn mark_running(homes: &[Place], all: &mut [&mut Conversation]) {
    if all.is_empty() {
        return;
    }
    for c in all.iter_mut().filter(|c| c.only_here()) {
        c.running = c.journal.as_deref().is_some_and(crate::chat::journal::held_at);
    }
    let folders: Vec<PathBuf> = homes.iter().filter_map(|(agent, home, _)| (agent.locks)(home.as_deref()?)).collect();
    let held = Held::look(&folders);
    for (agent, home, profile) in homes {
        let Some(home) = home else { continue };
        let running = (agent.running)(home, &held);
        // Each by what its own folder says: another account's knows nothing
        // of this one's.
        for c in all.iter_mut().filter(|c| c.agent == agent.name && c.profile == *profile && !c.only_here()) {
            c.running = running.contains(&c.id);
        }
    }
}

/// The conversation `id` of `agent`, looked up anew: what its agent keeps
/// of it now, its folder whether or not it is there still.
///
/// In its agent's usual folder first, then in `others`: which of them keeps
/// it says through which profile it goes on, whatever the asker says. A
/// chat known from its journal alone, by that: also one whose agent keeps
/// nothing of it any more, by what that called it. Why, where nobody can tell
/// now whether it is there.
pub fn find(agent: &str, id: &str, others: &[Elsewhere]) -> Result<Option<Conversation>, String> {
    find_among(agent, id, &places(others), &crate::chat::journal::folders(), |_| true)
}

/// The same of one account alone, for another may have one by the same name,
/// as a copy that a person made of its file has: the account that keeps its own
/// in `folder`, or, where that is none, in its agent's usual one.
pub fn find_kept_in(agent: &str, id: &str, others: &[Elsewhere], folder: Option<&Path>) -> Result<Option<Conversation>, String> {
    let mut places = places(others);
    places.retain(|(_, home, profile)| folder.map_or(profile.is_empty(), |folder| home.as_deref().is_some_and(|home| same(home, folder))));
    let theirs = |profile: &str| match folder {
        Some(folder) => crate::profiles::keeps(profile).is_some_and(|keeps| same(&keeps, folder)),
        // One that has its agent keep its own where it does.
        None => profile.is_empty() || crate::profiles::read().known(profile).is_some_and(|known| known.keeps().is_none()),
    };
    find_among(agent, id, &places, &crate::chat::journal::folders(), theirs)
}

/// The same in `places` and, of the accounts that are meant, which `theirs`
/// knows by their profiles, among the chats in `chats`.
fn find_among(agent: &str, id: &str, places: &[Place], chats: &[PathBuf], theirs: impl Fn(&str) -> bool) -> Result<Option<Conversation>, String> {
    let mut found = if crate::chat::journal::valid(id) {
        journals::find(agent, id, chats)?
    } else {
        let Some(agent) = self::agent(agent) else { return Ok(None) };
        let unread = std::cell::Cell::new(None);
        let kept = |id: &str| {
            places.iter().filter(|(of, ..)| of.name == agent.name).find_map(|(agent, home, profile)| match find_in(agent, home.as_deref()?, profile, id) {
                Ok(found) => found,
                Err(why) => {
                    unread.set(Some(why));
                    None
                }
            })
        };
        if let Some(found) = moved::find(agent.name, id, kept) {
            return Ok(Some(found));
        }
        // It may be there: nobody knows now that its agent has it no more.
        if let Some(why) = unread.take() {
            return Err(why);
        }
        journals::of_session(agent.name, id, chats, theirs, &mut memo())?
    };
    mark_running(&[], &mut found.iter_mut().collect::<Vec<_>>());
    Ok(found)
}

/// The folder of its agent that `c` is kept in: none of a chat known from its
/// journal alone.
pub fn home_of(c: &Conversation, others: &[Elsewhere]) -> Option<PathBuf> {
    if c.only_here() { None } else { home_through(c, others) }
}

/// The folder in which its agent keeps what goes on through its profile, where
/// that says one.
fn home_through(c: &Conversation, others: &[Elsewhere]) -> Option<PathBuf> {
    places(others).into_iter().find(|(of, _, profile)| of.name == c.agent && *profile == c.profile).and_then(|(_, home, _)| home)
}

/// What the agent of the chat `c`, which is known from its journal alone, calls
/// the conversation it goes on with, and the folder that keeps it, where anybody
/// can tell.
pub fn goes_on_with(c: &Conversation, others: &[Elsewhere]) -> Option<(String, Option<PathBuf>)> {
    Some((journals::session(c)?, home_through(c, others)))
}

/// Whether what `agent` has by the name `id` in its folder `one` and in its
/// folder `other` are two conversations: each account has its own, and one may
/// be a copy of the other that a person made. Where the two folders share it by
/// a link, or one of them has none by that name, it is one.
pub fn two_of_one_name(agent: &str, id: &str, one: &Path, other: &Path) -> bool {
    one_of_one_name(agent, id, one, other) == Some(false)
}

/// The same the other way round, whether they are one: none where one of the two
/// folders has none by that name, or cannot be read now.
pub fn one_of_one_name(agent: &str, id: &str, one: &Path, other: &Path) -> Option<bool> {
    if same(one, other) {
        return Some(true);
    }
    Some(same(&record(agent, id, one)?, &record(agent, id, other)?))
}

/// The file of what `agent` has by the name `id` in its folder `home`.
fn record(agent: &str, id: &str, home: &Path) -> Option<PathBuf> {
    let read = (self::agent(agent)?.read)(home, &mut Memo::default(), Some(id));
    read.into_iter().find(|c| c.id == id).map(|c| c.file)
}

/// The accounts that have another conversation of `agent` by the name `id` than
/// the one in its folder `own`: by the profile each goes on through, which is
/// none for its usual folder.
pub fn others_by_that_name(agent: &str, id: &str, own: &Path, others: &[Elsewhere]) -> Vec<String> {
    let another = |(of, home, _): &Place| of.name == agent && home.as_deref().is_some_and(|home| two_of_one_name(agent, id, own, home));
    places(others).into_iter().filter(another).map(|(.., profile)| profile).collect()
}

/// Those of `agent` that it calls by a name which begins so, the newest first.
pub fn beginning(agent: &str, begins: &str, others: &[Elsewhere]) -> Vec<Conversation> {
    let mut all = all_in(&places(others), &crate::chat::journal::folders(), &mut memo());
    all.retain(|c| c.agent == agent && c.id.starts_with(begins));
    all
}

/// The one `agent` keeps by the name `id` in its folder `home`; why, where it
/// was not found and something there could not be read.
fn find_in(agent: &'static Agent, home: &Path, profile: &str, id: &str) -> Result<Option<Conversation>, String> {
    if !crate::chat::session_id(agent.name, id) {
        return Ok(None);
    }
    let mut memo = Memo::default();
    let found = (agent.read)(home, &mut memo, Some(id));
    let Some(mut found) = found.into_iter().filter(|c| c.id == id).max_by_key(|c| c.used) else {
        return memo.unread.remove(agent.name).map_or(Ok(None), |why| Err(unread(&why)));
    };
    profile.clone_into(&mut found.profile);
    mark_running(&[(agent, Some(home.to_owned()), profile.to_owned())], &mut [&mut found]);
    Ok(Some(found))
}

/// Every file Claude Code keeps a conversation in: in its usual folder, then
/// in `others`. None where one of these cannot be looked into now.
pub fn records_of_claude(others: &[Elsewhere]) -> Option<Vec<PathBuf>> {
    let homes = places(others).into_iter().filter(|(of, ..)| of.name == "claude").filter_map(|(_, home, _)| home);
    let all: Option<Vec<Vec<PathBuf>>> = homes.map(|home| claude::records(&home)).collect();
    Some(all?.into_iter().flatten().collect())
}

/// Whether `agent` keeps the conversation `id` in its folder `home`, and then
/// whether a live program has it. None where it is not there, or cannot be read
/// now.
pub fn kept_in(agent: &str, home: &Path, id: &str) -> Option<bool> {
    find_in(self::agent(agent)?, home, "", id).ok()?.map(|found| found.running)
}

/// The command that resumes it, as ADR 0006 knows it.
pub fn command(agent: &str, id: &str) -> Option<Vec<String>> {
    let argv: Vec<String> = match agent {
        "claude" => ["claude", "--resume", id].map(str::to_owned).to_vec(),
        "codex" => ["codex", "resume", id].map(str::to_owned).to_vec(),
        "antigravity" => crate::antigravity::resumed(id),
        "pi" => ["pi", "--session", id].map(str::to_owned).to_vec(),
        "opencode" => ["opencode", "--session", id].map(str::to_owned).to_vec(),
        _ => return None,
    };
    crate::resume::trusted(&argv)
}

/// Why one asked for is not resumed: its agent keeps it no longer.
pub const GONE: &str = "That conversation is no longer there.";

/// Why one asked for is not told of, nor resumed: it may be there.
pub fn unread(why: &str) -> String {
    format!("That conversation could not be read ({why}).")
}

/// Why one is not resumed while a program outside Moonship has it: two
/// programs writing one conversation would tangle it.
pub const RUNNING: &str = "This conversation is running outside Moonship. Resume it once it has ended there.";

/// Why one is not resumed where its folder is gone: its agent finds it
/// only there. A long path is cut, so that the sentence stays short.
pub fn gone(folder: &str) -> String {
    let mut end = folder.len().min(300);
    while !folder.is_char_boundary(end) {
        end -= 1;
    }
    let cut = if end < folder.len() { "…" } else { "" };
    format!("Its folder is gone: {}{cut}", &folder[..end])
}

/// Why one is not resumed as a chat.
pub fn not_as_chat(agent: &str) -> String {
    format!("{} cannot go on as a chat yet. Resume it in a Terminal.", title(agent))
}

/// Whether the agent's program is on this computer.
pub fn installed(agent: &str) -> bool {
    self::agent(agent).is_some_and(|agent| crate::directory::program(agent.program).is_some())
}

/// Why it is not resumed, where its agent is not installed.
pub fn not_installed(agent: &str) -> String {
    format!("{} is not installed on this computer.", title(agent))
}

impl Conversation {
    /// Whether it is known from the journal of its chat here alone: it opens
    /// again as that chat, to be read whether or not its agent is here still.
    pub fn only_here(&self) -> bool {
        crate::chat::journal::valid(&self.id)
    }

    /// Under which account or on which computer it goes on, where it went there
    /// and nothing was said here since: two of one name are told apart by it.
    fn went_on(&self) -> Option<crate::chat::carry::kept::Carried> {
        use crate::chat::carry::kept;
        let went = kept::went(self.agent, &self.id).filter(|went| self.used as f64 <= went.at + WRITES)?;
        // The one it goes on as knows which account it is from: another may
        // have one by this name too.
        let keeps = |profile: &str| Some(profile).filter(|profile| !profile.is_empty()).and_then(crate::profiles::keeps);
        let own = |from: kept::Carried| from.profile == self.profile || keeps(&from.profile) == keeps(&self.profile);
        kept::came(self.agent, &went.session).is_none_or(own).then_some(went)
    }

    /// As `projects conversations` tells it: whether it can go on as a
    /// chat here, and the Terminal it is open in, if it is.
    pub fn json(&self, chat: bool, terminal: Option<u32>) -> String {
        let mut text = format!(
            r#"{{"agent":"{}","id":{},"title":{},"folder":{},"used":{}"#,
            self.agent,
            quoted(&self.id),
            quoted(&self.title),
            quoted(&self.folder),
            self.used
        );
        if chat || self.only_here() {
            text += r#","chat":true"#;
        }
        if self.only_here() {
            text += r#","journal":true"#;
        }
        if self.running {
            text += r#","running":true"#;
        }
        if let Some(terminal) = terminal {
            text += &format!(r#","terminal":{terminal}"#);
        }
        if !self.profile.is_empty() {
            text += &format!(r#","profile":{}"#, quoted(&self.profile));
        }
        if !self.branch.is_empty() {
            text += &format!(r#","branch":{}"#, quoted(&self.branch));
        }
        if let Some(went) = self.went_on() {
            text += &format!(r#","wentOn":{{"to":{},"of":{}}}"#, quoted(&went.to), quoted(&went.of));
        }
        text + "}"
    }
}

/// So long after it went on elsewhere its agent may write to it still, in ms.
const WRITES: f64 = 60_000.0;

/// A person's words as a title: their first line that has any, behind what
/// they quote where something is, without control characters and marks that
/// turn text around, blanks made one, and at most `TITLE` characters, never
/// cutting a character that is drawn as one.
pub fn titled(text: &str) -> Option<String> {
    let lines = || text.split(['\r', '\n', '\u{2028}', '\u{2029}']).filter(|line| !line.trim().is_empty());
    let line = lines().find(|line| !line.starts_with('>')).or_else(|| lines().next())?;
    let shown: String = crate::projects::unplaced(line).chars().filter(|&c| !c.is_control() && !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    let words = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut title = String::new();
    let mut count = 0;
    for cluster in vt::graphemes(&words) {
        count += cluster.chars().count();
        if count > TITLE {
            break;
        }
        title.push_str(cluster);
    }
    let title = title.trim_end().to_owned();
    (!title.is_empty()).then_some(title)
}

/// Milliseconds since 1970 of a time.
fn ms(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The lines of the last `most` bytes of a file `len` long: the first of
/// them only if it is whole, as it is where they begin at the file's start.
fn last_lines(path: &Path, len: u64, most: u64) -> io::Result<Vec<String>> {
    let from = len.saturating_sub(most);
    let mut file = std::fs::File::open(path)?;
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(most).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.split('\n');
    if from > 0 {
        lines.next();
    }
    Ok(lines.filter(|line| !line.is_empty()).map(str::to_owned).collect())
}

/// What `told` makes of the last lines of the file at `path`: of its last
/// `most` bytes, and of more where that is not `enough`, as one that was named
/// over and over, or given very long words, fills them alone.
fn from_its_end<T>(path: &Path, mut most: u64, told: impl Fn(Vec<String>) -> T, enough: impl Fn(&T) -> bool) -> io::Result<T> {
    let len = std::fs::metadata(path)?.len();
    loop {
        let told = told(last_lines(path, len, most)?);
        if most >= len || enough(&told) {
            return Ok(told);
        }
        most = most.saturating_mul(16);
    }
}

/// The JSON string whose opening quote is at `at` in `text`, read, if it
/// ends there.
fn string_at(text: &str, at: usize) -> Option<String> {
    let rest = text.get(at..)?;
    let mut escaped = false;
    let end = rest.char_indices().skip(1).find_map(|(i, c)| {
        let end = !escaped && c == '"';
        escaped = !escaped && c == '\\';
        end.then_some(i)
    })?;
    crate::json::parse(&rest[..=end])?.as_str().map(str::to_owned)
}

/// Each value of `"key":"…"` in `text`, in order: a key, as a quote inside a
/// string is written `\"`.
fn strings<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = String> + 'a {
    let pattern = format!("\"{key}\":\"");
    text.match_indices(&pattern).collect::<Vec<_>>().into_iter().filter_map(move |(at, found)| string_at(text, at + found.len() - 1))
}

#[cfg(test)]
mod tests;
