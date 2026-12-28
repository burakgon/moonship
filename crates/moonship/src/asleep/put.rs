//! The way from the press to the Core, walked by whoever asks: it is seen what
//! an agent would lose, its conversation is kept, its memory is counted, and
//! the Core puts it to sleep as it was looked at. All of it on the agent's own
//! computer, and none of it on the Core's loop.
use super::given::given;
use super::{BEGAN, FOLDER_GONE, Lost, NO_TIME, NO_WAY_BACK, NOT_ONE, Told, WORKING, passes};
use crate::agents::Agent;
use crate::bridge::preview::shown_name;
use crate::chat::{self, There, js::J};
use crate::core::SHELLS;
use crate::profiles::{self, Through};
use crate::sys::{self, Pid, Process, Stream};
use crate::wire::{Reply, Request};
use crate::{antigravity, cli, codex, projects};
use std::collections::{BTreeMap, HashSet};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How often an agent is looked at that began something each time before it
/// was put to sleep, and how long after.
const TRIES: usize = 3;
const AGAIN: Duration = Duration::from_millis(300);
/// How many are looked at at a time.
const AT_ONCE: usize = 4;
/// Until when one is begun with, so that who asks, for `TAKES`, hears of all:
/// one takes three quarters of a minute at the very most.
const LAST: Duration = Duration::from_secs(100);
/// A program that an agent started this soon after itself, in no shell, it
/// has for itself: an MCP server.
const WITH_IT: u64 = 10_000_000;
/// What Claude Code runs for a moment, as the command that draws a line of its
/// screen, is over by then, and is none that it left running.
const PASSING: Duration = Duration::from_millis(600);
/// For how long nothing is drawn by one at rest that tells no Status: at work
/// something turns on its screen, or at least counts the seconds.
const STILL: Duration = Duration::from_millis(1200);

/// What the server that every Codex shares runs for one of them.
struct Served {
    server: PathBuf,
    commands: Vec<codex::login::Left>,
}

/// How one is put to sleep: once it is quiet, its person `Knowing` what it
/// loses; or as it is, for it heard no Stop.
#[derive(Clone, Copy)]
enum How<'a> {
    Knowing(&'a [&'a str]),
    Hard,
}

/// What came of one.
enum Came {
    /// It sleeps, and so many bytes are free again.
    Sleeps(u64),
    /// It would lose this, of which the person was not told.
    Asks(Vec<Lost>),
    /// It stays awake: why.
    Stays(String),
}

pub(super) fn put(core: &mut UnixStream, ids: &[u32], knowing: &[&str]) -> Told {
    let mut seen = HashSet::new();
    let ids: Vec<u32> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    let until = Instant::now() + LAST;
    let next = AtomicUsize::new(0);
    let came: Vec<Mutex<Option<Came>>> = ids.iter().map(|_| Mutex::default()).collect();
    let work = |core: &mut UnixStream| {
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let (Some(&id), Some(came)) = (ids.get(at), came.get(at)) else { return };
            let one = if Instant::now() < until { one(core, id, knowing) } else { Came::Stays(NO_TIME.into()) };
            *came.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(one);
        }
    };
    std::thread::scope(|scope| {
        for _ in 1..ids.len().min(AT_ONCE) {
            scope.spawn(|| cli::local_connection(false).ok().flatten().map(|mut core| work(&mut core)));
        }
        work(core);
    });
    let mut told = Told::default();
    for (id, came) in ids.into_iter().zip(came) {
        match came.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner) {
            Some(Came::Sleeps(freed)) => told.slept.push((id, freed)),
            Some(Came::Asks(lost)) => told.asks.push((id, lost)),
            Some(Came::Stays(why)) => told.stays.push((id, why)),
            None => told.stays.push((id, NO_TIME.into())),
        }
    }
    told
}

/// What the agent in Terminal `id` started and left running: nothing of one
/// that is not to be put to sleep.
pub(super) fn runs(core: &mut UnixStream, id: u32) -> Option<Lost> {
    let agent = look(core, id, How::Knowing(&Lost::KINDS)).ok()??;
    let all = Processes::now();
    let left = agent.left(&all);
    agent.runs(&all, &all.of_terminal(agent.top, agent.pid, &left), &left, agent.served(&all).as_ref())
}

/// The agent of every tab but the one looked at: what is no such agent goes
/// without a word.
pub(super) fn quiet(core: &mut UnixStream) -> Result<Told, String> {
    let sidebar = match cli::exchange(core, &Request::Layout) {
        Ok(Reply::Sidebar(sidebar)) => sidebar,
        Ok(Reply::Failed { reason }) => return Err(reason),
        other => return Err(other.err().map_or_else(|| "The Core answered oddly.".to_owned(), |e| e.to_string())),
    };
    let mut ids = Vec::new();
    sidebar.rows.iter().for_each(|row| row.terminals(&mut ids));
    ids.retain(|id| Some(*id) != sidebar.focus);
    let mut told = put(core, &ids, &[]);
    told.stays.retain(|(_, why)| why != NOT_ONE);
    Ok(told)
}

/// Why one is not ended that nobody could start again in its place.
const NO_WAY: &str = "Its conversation could not be opened again there.";

/// Puts the agent in Terminal `id` to sleep as it is, at work or not. An error
/// is why it stays awake.
pub(super) fn hard(core: &mut UnixStream, id: u32) -> Result<(), String> {
    match look(core, id, How::Hard).map_err(|why| if why == super::NOT_ONE { NO_WAY.to_owned() } else { why })? {
        Some(agent) => agent.sleep(core, How::Hard).map(drop),
        None => Ok(()),
    }
}

fn one(core: &mut UnixStream, id: u32, knowing: &[&str]) -> Came {
    let how = How::Knowing(knowing);
    let mut moves = BEGAN;
    for turn in 0..TRIES {
        if turn > 0 {
            std::thread::sleep(AGAIN);
        }
        let came = look(core, id, how).and_then(|agent| match agent {
            Some(agent) => {
                // Of one that tells no Status, nobody saw it at rest before.
                moves = if agent.told.flag("tells") { BEGAN } else { WORKING };
                agent.sleep(core, how)
            }
            None => Ok(Came::Sleeps(0)),
        });
        match came {
            // Somebody else pressed at the same moment, and was first.
            Ok(Came::Asks(_)) | Err(_) if matches!(look(core, id, how), Ok(None)) => return Came::Sleeps(0),
            Ok(came) => return came,
            // It was quiet when it was looked at first.
            Err(why) if why == BEGAN || turn > 0 && passes(&why) => {}
            Err(why) => return Came::Stays(why),
        }
    }
    Came::Stays(moves.into())
}

/// An agent that can be put to sleep, as its Core tells of it for that.
struct Looked {
    told: J,
    terminal: u32,
    agent: Agent,
    pid: Pid,
    started: u64,
    /// What its Terminal began with.
    top: Pid,
}

/// Looks at the agent in Terminal `terminal`. An error is why it stays awake;
/// none is one that sleeps already.
fn look(core: &mut UnixStream, terminal: u32, how: How) -> Result<Option<Looked>, String> {
    let id = terminal.to_string();
    let hard = matches!(how, How::Hard);
    let kinds = if let How::Knowing(kinds) = how { kinds.join(",") } else { String::new() };
    let words: &[&str] = match how {
        How::Hard => &["sleep-look", &id, "hard"],
        How::Knowing([]) => &["sleep-look", &id],
        How::Knowing(_) => &["sleep-look", &id, "knowing", &kinds],
    };
    let older = |why: String| if hard && why == projects::UNKNOWN { crate::who::OLDER.to_owned() } else { why };
    let mut ask = || Ok::<_, String>(J::parse(&projects::access_with(core, words).map_err(older)?).unwrap_or_default());
    let mut told = ask()?;
    // Neither its screen nor its Status may know yet of what was typed there
    // right before.
    for _ in 1..TRIES {
        if hard || !told.flag("just") {
            break;
        }
        std::thread::sleep(AGAIN);
        told = ask()?;
    }
    if told.flag("asleep") {
        return Ok(None);
    }
    if let Some(why) = told.str("why") {
        return Err(why.to_owned());
    }
    if told.flag("just") && !hard {
        return Err(BEGAN.to_owned());
    }
    let pid = |name: &str| told.num(name).map(|pid| pid as Pid).filter(|pid| *pid > 1);
    let looked = || Some((told.str("agent").and_then(Agent::offered)?, pid("pid")?, told.num("started")? as u64, pid("top")?));
    let (agent, pid, started, top) = looked().ok_or(NOT_ONE)?;
    // Asked here, and not by the Core: on a drive that does not answer this
    // waits, and every Terminal would wait with that.
    if !Path::new(told.str("folder").unwrap_or_default()).is_dir() {
        return Err(FOLDER_GONE.into());
    }
    Ok(Some(Looked { told, terminal, agent, pid, started, top }))
}

impl Looked {
    fn text(&self, name: &str) -> &str {
        self.told.str(name).unwrap_or_default()
    }

    /// Puts it to sleep, unless it would lose something its person does not
    /// know of. An error is why it stays awake.
    fn sleep(self, core: &mut UnixStream, how: How) -> Result<Came, String> {
        let hard = matches!(how, How::Hard);
        let began = Instant::now();
        let all = Processes::now();
        let left = self.left(&all);
        let its = all.of_terminal(self.top, self.pid, &left);
        // A Pi that began before the last update tells nothing of a message it
        // holds until the files are kept (`pi-v2.js`): that program runs.
        let keeps = |pid: &Pid| sys::arguments(*pid).windows(3).any(|words| words == ["chat", "keep", "pi"]);
        if !hard && self.agent == Agent::Pi && its.iter().any(keeps) {
            return Err(WORKING.into());
        }
        let There { typed, busy, mut works } = crate::screen_of(&self.terminal.to_string()).map(|screen| chat::field_there(&screen, self.agent)).unwrap_or_default();
        let (tells, seen) = (self.told.flag("tells"), works.rights);
        if busy && !tells && !hard {
            return Err(WORKING.into());
        }
        let record = (self.agent == Agent::Claude).then(|| chat::record_there(self.pid, self.text("session"))).flatten();
        let (effort, goes_on) = record.as_ref().map_or((None, false), |record| chat::at_rest(record, self.started));
        if !works.words.iter().any(|word| word == "--effort") {
            works.words.extend(effort.into_iter().flat_map(|effort| ["--effort".into(), effort]));
        }
        let taken_back = || {
            !seen
                || match self.agent {
                    // What its page of them did is written down once that is closed.
                    Agent::Claude => record.as_ref().is_none_or(|record| chat::took_back(record, self.started)),
                    Agent::Antigravity => antigravity::took_back(self.pid, self.started),
                    _ => false,
                }
        };
        let folder = sys::folder(self.pid).unwrap_or_else(|| self.text("folder").to_owned());
        let words = given(self.agent, &sys::arguments(self.pid), &self.profile_gives(), &folder, works, taken_back);
        let served = self.served(&all);
        if !hard && self.helper_works(served.as_ref()) {
            return Err(WORKING.into());
        }

        let mut lost = Vec::new();
        match typed {
            Some(false) => {}
            Some(true) => lost.push(Lost::Typed),
            None => lost.push(Lost::Unseen),
        }
        // Whoever ends it as it is was told before they had it done.
        if let How::Knowing(knowing) = how {
            lost.extend(self.runs(&all, &its, &left, served.as_ref()));
            lost.extend(goes_on.then_some(Lost::Loop));
            lost.extend(record.as_ref().is_some_and(|record| chat::has_tasks(record)).then_some(Lost::Later));
            lost.extend((!words.lost.is_empty()).then_some(Lost::Words(words.lost)));
            lost.extend((!seen && matches!(self.agent, Agent::Claude | Agent::Antigravity)).then_some(Lost::Mode));
            lost.retain(|lost| !knowing.contains(&lost.kind()));
        } else {
            lost.clear();
        }
        if !lost.is_empty() {
            return Ok(Came::Asks(lost));
        }

        // The Core takes it only if nothing was drawn since.
        if !tells && !hard {
            std::thread::sleep(STILL.saturating_sub(began.elapsed()));
        }
        let path = PathBuf::from(self.text("path"));
        // It sleeps all the same where that fails, and its chat says so.
        let not_kept = self.told.flag("followed").then(|| chat::keep_whole(self.terminal, &path).err()).flatten();
        let mut programs = its;
        programs.extend(served.iter().flat_map(|served| &served.commands).filter_map(|(_, pid)| *pid).flat_map(|pid| all.under(pid)));
        let freed = programs.iter().map(|pid| sys::footprint(*pid)).sum();
        // Under a name nobody can write down it would wake in another home.
        let home = self.home().ok_or(NO_WAY_BACK)?;
        let there = !home.is_empty() && super::kept(self.agent, self.text("session"), &home.iter().map(|(name, value)| (*name, value.as_deref())).collect::<Vec<_>>()).is_some();
        let pair = |a: J, b: J| J::Arr(vec![a, b]);
        let looked = J::obj()
            .with("key", self.text("key"))
            .with("pid", f64::from(self.pid))
            .with("started", self.started)
            .with("session", self.text("session"))
            .with("reports", self.told.num("reports").unwrap_or_default())
            .with("keys", self.told.num("keys").unwrap_or_default())
            .with("drawn", self.told.num("drawn").unwrap_or_default())
            .with("words", words.again.iter().map(J::from).collect::<Vec<_>>())
            .with("home", home.iter().map(|(name, value)| pair(J::from(*name), value.as_ref().map_or(J::Null, J::from))).collect::<Vec<_>>())
            .with("programs", programs.iter().filter_map(|pid| Some(pair(J::from(f64::from(*pid)), J::from(all.0.get(pid)?.0.started)))).collect::<Vec<_>>())
            .with("there", there);
        if let Err(why) = projects::access_with(core, &[if hard { "sleep-hard" } else { "sleep-now" }, &self.terminal.to_string(), &looked.text()]) {
            let _ = std::fs::remove_file(&path);
            return Err(if passes(&why) { BEGAN.into() } else { why });
        }
        if let Some(why) = not_kept {
            eprintln!("moonship: the conversation in Terminal {} is not kept while it sleeps: {why}", self.terminal);
        }
        // What it left running for the conversation is no program of its own.
        if let Some(Served { server, .. }) = served.filter(|served| !served.commands.is_empty()) {
            codex::login::end_left(&server, self.text("session"));
        }
        Ok(Came::Sleeps(freed))
    }

    /// The words its profile gives it at every start, as that is now.
    fn profile_gives(&self) -> Vec<String> {
        let through = Through { profile: self.text("profile"), extras: self.text("extras") };
        let start = Some(through).filter(|through| !through.profile.is_empty()).and_then(|through| profiles::read().start(&[], Some(through), "").ok().flatten());
        let line = start.and_then(|start| start.env.into_iter().find(|(name, _)| name == profiles::ARGUMENTS));
        line.and_then(|(_, line)| crate::settings::words(&line)).unwrap_or_default()
    }

    /// The variables that say where it keeps its own, each as it has it: with
    /// a value, or not at all. Empty where the system tells nothing of them,
    /// and none where one is no text.
    fn home(&self) -> Option<Vec<(&'static str, Option<String>)>> {
        let has = sys::variables(self.pid);
        let own = match self.agent {
            Agent::Claude => Some("CLAUDE_CONFIG_DIR"),
            Agent::Codex => Some("CODEX_HOME"),
            Agent::Pi => Some("PI_CODING_AGENT_DIR"),
            Agent::OpenCode | Agent::Antigravity | Agent::Acp(_) => None,
        };
        let names = ["HOME"].into_iter().chain(own).filter(|_| !has.is_empty());
        names.map(|name| match has.get(name) {
            Some(value) => Some((name, Some(value.to_str()?.to_owned()))),
            None => Some((name, None)),
        }).collect()
    }

    /// The commands a Codex left running where they are the shared server's,
    /// which runs them for it, and where that listens.
    fn served(&self, all: &Processes) -> Option<Served> {
        if self.agent != Agent::Codex || !codex::shares(self.pid) {
            return None;
        }
        let server = codex::server(self.pid)?;
        let mut commands = codex::login::left_running(&server, self.text("session"))?;
        commands.iter_mut().for_each(|(_, pid)| *pid = pid.filter(|pid| all.0.contains_key(pid)));
        Some(Served { server, commands })
    }

    /// The commands a Codex left running that runs them by itself: each in a
    /// session of its own, and not spoken with as a server for its tools is.
    fn left(&self, all: &Processes) -> Vec<Pid> {
        if self.agent != Agent::Codex || codex::shares(self.pid) {
            return Vec::new();
        }
        let session = |pid: Pid| all.0.get(&pid).map(|(_, session)| *session);
        let own = |pid: &Pid| session(*pid) == Some(*pid) && all.parent(*pid).and_then(session) == session(self.pid);
        let mut left: Vec<Pid> = all.under(self.pid).into_iter().filter(|pid| own(pid) && sys::streams(*pid)[0] != Stream::Program && !for_others(&sys::arguments(*pid))).collect();
        if !left.is_empty() {
            std::thread::sleep(PASSING);
            left.retain(|pid| all.still(*pid));
        }
        left
    }

    /// Whether a sub-agent of a Codex is at work. It goes on after the turn that
    /// began it, and the Status says that this one is done.
    fn helper_works(&self, served: Option<&Served>) -> bool {
        let session = self.text("session");
        self.agent == Agent::Codex
            && match served {
                Some(served) => codex::login::helper_works(&served.server, session).unwrap_or_default(),
                None => codex::helper_works(self.pid, session),
            }
    }

    /// The programs that end with it and were not only for it: what it says or
    /// is seen to have left running, or else what serves others on a port, and
    /// what else runs in its shell.
    fn runs(&self, all: &Processes, its: &[Pid], left: &[Pid], served: Option<&Served>) -> Option<Lost> {
        // Each command is in a shell with a session of its own right below it,
        // which its MCP servers are not. One that is done at once is none.
        let shells = |told: usize| {
            let own = |pid: &Pid| all.parent(*pid) == Some(self.pid) && all.is_shell(*pid) && all.0.get(pid).is_some_and(|(_, session)| session == pid);
            let mut shells: Vec<Pid> = its.iter().copied().filter(own).collect();
            if shells.len() > told {
                std::thread::sleep(PASSING);
                shells.retain(|pid| all.still(*pid));
            }
            shells
        };
        let (mut names, mut count) = match (self.agent, served) {
            (Agent::Claude, _) => {
                let told = self.told.num("runs").map_or(0, |runs| runs as usize);
                let shells = shells(told);
                (shells.iter().filter_map(|pid| all.runs_in(*pid)).collect(), told.max(shells.len()))
            }
            (_, Some(Served { commands, .. })) => (commands.iter().filter_map(|(command, pid)| pid.and_then(|pid| all.runs_in(pid)).or_else(|| named(command))).collect(), commands.len()),
            (Agent::Codex, None) => (left.iter().filter_map(|pid| all.runs_in(*pid)).collect(), left.len()),
            _ => {
                // Pi tells nobody of a command that a person runs in it.
                let shells = shells(0);
                let below = its.iter().copied().filter(|pid| self.serves(all, *pid) && !all.above(*pid).iter().any(|above| shells.contains(above)));
                let mut names = distinct(below.filter_map(|pid| all.name(pid)).collect());
                let count = names.len() + shells.len();
                names.extend(shells.iter().filter_map(|pid| all.runs_in(*pid)));
                (names, count)
            }
        };
        if names.len() != count {
            names.clear();
        }
        if self.told.flag("typed") {
            let jobs = all.jobs(self.top, self.pid);
            // Beside commands nobody can name, all are counted.
            if names.len() == count {
                names.extend(jobs.iter().cloned());
            }
            count += jobs.len();
        }
        let names = distinct(names);
        (count > 0).then_some(Lost::Runs { names, count })
    }

    /// Whether its program `pid` listens on a port and is a command's, not a
    /// server it has for itself.
    fn serves(&self, all: &Processes, pid: Pid) -> bool {
        let Some(first) = all.above(pid).into_iter().find(|above| all.parent(*above) == Some(self.pid)) else { return false };
        let late = all.0.get(&first).is_some_and(|(process, _)| process.started > self.started + WITH_IT);
        late && all.is_shell(first) && sys::listens(pid)
    }
}

/// The program that a command line names, where that is more than a shell.
fn named(command: &str) -> Option<String> {
    let first = command.split_whitespace().next()?;
    let name = Path::new(first).file_name()?.to_str()?;
    (!SHELLS.contains(&name)).then(|| shown_name(name)).filter(|name| !name.is_empty())
}

/// Each name once.
fn distinct(names: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    names.into_iter().filter(|name| seen.insert(name.clone())).collect()
}

/// The processes of this computer at one moment, each with its session.
struct Processes(BTreeMap<Pid, (Process, Pid)>);

impl Processes {
    fn now() -> Processes {
        Processes(sys::processes().into_iter().filter_map(|pid| Some((pid, (sys::process(pid)?, sys::session(pid)?)))).collect())
    }

    fn parent(&self, pid: Pid) -> Option<Pid> {
        self.0.get(&pid).map(|(process, _)| process.parent)
    }

    /// Whether the same process runs now, too.
    fn still(&self, pid: Pid) -> bool {
        self.0.get(&pid).is_some_and(|(then, _)| sys::process(pid).is_some_and(|now| now.started == then.started))
    }

    fn is_shell(&self, pid: Pid) -> bool {
        self.0.get(&pid).is_some_and(|(process, _)| SHELLS.contains(&process.name.trim_start_matches('-')))
    }

    fn name(&self, pid: Pid) -> Option<String> {
        self.0.get(&pid).map(|(process, _)| shown_name(&process.name)).filter(|name| !name.is_empty())
    }

    /// Those `pid` started that still run, the first begun first.
    fn children(&self, pid: Pid) -> Vec<Pid> {
        let mut children: Vec<(u64, Pid)> = self.0.iter().filter(|(_, (process, _))| process.parent == pid).map(|(child, (process, _))| (process.started, *child)).collect();
        children.sort_unstable();
        children.into_iter().map(|(_, child)| child).collect()
    }

    /// `pid`, what started that, and so on.
    fn above(&self, pid: Pid) -> Vec<Pid> {
        let mut above = vec![pid];
        while let Some(next) = above.last().and_then(|pid| self.parent(*pid)).filter(|next| *next > 1 && !above.contains(next)) {
            above.push(next);
        }
        above
    }

    /// `pid` with all below it.
    fn under(&self, pid: Pid) -> Vec<Pid> {
        let mut under = vec![pid];
        let mut at = 0;
        while let Some(&next) = under.get(at) {
            at += 1;
            let more: Vec<Pid> = self.children(next).into_iter().filter(|child| !under.contains(child)).collect();
            under.extend(more);
        }
        under.retain(|pid| self.0.contains_key(pid));
        under
    }

    /// The program that shell `pid` runs, by its name: none where that is the
    /// shell itself.
    fn runs_in(&self, pid: Pid) -> Option<String> {
        let mut at = pid;
        for _ in 0..16 {
            if !self.is_shell(at) && !self.shuts_in(at) {
                return self.name(at);
            }
            at = *self.children(at).first()?;
        }
        None
    }

    /// Whether process `pid` only keeps what it runs from the rest of the
    /// computer, as Codex and Claude Code have it on Linux.
    fn shuts_in(&self, pid: Pid) -> bool {
        let codexs = || sys::arguments(pid).first().is_some_and(|first| first.rsplit('/').next() == Some("codex-linux-sandbox"));
        self.0.get(&pid).is_some_and(|(process, _)| process.name == "bwrap" || codexs())
    }

    /// All that ends with the Terminal that began with `top`, its `agent`
    /// first: the session of that, what the agent `left` running, and what
    /// those started in sessions of their own.
    fn of_terminal(&self, top: Pid, agent: Pid, left: &[Pid]) -> Vec<Pid> {
        let session = self.0.iter().filter(|(pid, (_, session))| *session == top && **pid != agent).map(|(pid, _)| *pid);
        let mut its: Vec<Pid> = std::iter::once(agent).chain(session).chain(left.iter().copied()).collect();
        let mut at = 0;
        while let Some(&next) = its.get(at) {
            at += 1;
            let more: Vec<Pid> = self.children(next).into_iter().filter(|child| !its.contains(child) && self.goes_with(*child, next)).collect();
            its.extend(more);
        }
        its.retain(|pid| self.0.contains_key(pid));
        its
    }

    /// Whether `child` ends with the one `above` it, which started it. In a
    /// session of its own that is what a shell runs, or what is spoken with as
    /// a server is; not a server that others use as well, nor a browser that
    /// was opened from there.
    fn goes_with(&self, child: Pid, above: Pid) -> bool {
        let session = |pid: Pid| self.0.get(&pid).map(|(_, session)| *session);
        if session(child) == session(above) {
            return true;
        }
        !for_others(&sys::arguments(child)) && (cfg!(target_os = "macos") || self.is_shell(above) || self.is_shell(child) || sys::streams(child)[0] == Stream::Program)
    }

    /// The names of what runs in the shell `top` beside the `agent` that was
    /// typed there: one for each of its jobs. What the shell itself has beside
    /// it, as for its prompt, is spoken with over pipes and knows nothing of
    /// the Terminal.
    fn jobs(&self, top: Pid, agent: Pid) -> Vec<String> {
        let group = |pid: Pid| self.0.get(&pid).map(|(process, _)| process.group);
        let mut known: HashSet<Pid> = self.above(agent).into_iter().chain(self.under(agent)).filter_map(group).collect();
        known.extend(group(top));
        let mut jobs: BTreeMap<Pid, Vec<Pid>> = BTreeMap::new();
        for (&pid, (process, session)) in &self.0 {
            if *session == top && !known.contains(&process.group) {
                jobs.entry(process.group).or_default().push(pid);
            }
        }
        let theirs = |pids: &Vec<Pid>| {
            let streams: Vec<[Stream; 3]> = pids.iter().map(|pid| sys::streams(*pid)).collect();
            streams.iter().flatten().any(|stream| *stream == Stream::Terminal) || !streams.iter().any(|streams| streams[0] == Stream::Program)
        };
        let first = |group: Pid, pids: &[Pid]| pids.iter().copied().min_by_key(|pid| (*pid != group, self.0.get(pid).map(|(process, _)| process.started)));
        let jobs = jobs.iter().filter(|(_, pids)| theirs(pids));
        jobs.filter_map(|(group, pids)| first(*group, pids)).filter_map(|pid| self.runs_in(pid).or_else(|| self.name(pid))).collect()
    }
}

/// Whether a program that was started with these `words` serves all
/// conversations of its agent: it goes on for the others.
fn for_others(words: &[String]) -> bool {
    let has = |word: &str| words.iter().any(|known| known == word);
    match Agent::started_with(words) {
        Some(Agent::Codex) => has("app-server"),
        Some(Agent::Antigravity) => has("server"),
        Some(Agent::OpenCode) => has("serve"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A number that no computer gives a process.
    const fn far(pid: Pid) -> Pid {
        1_000_000_000 + pid
    }

    /// The processes of a computer that is not there: of each its number, what
    /// started it, its group, its session and its name, begun in turn.
    fn computer(all: &[(Pid, Pid, Pid, Pid, &str)]) -> Processes {
        let process = |at: usize, parent: Pid, group: Pid, name: &str| Process { name: name.into(), parent: far(parent), foreground: 0, started: at as u64 + 1, tty: None, group: far(group), stopped: false };
        Processes(all.iter().enumerate().map(|(at, &(pid, parent, group, session, name))| (far(pid), (process(at, parent, group, name), far(session)))).collect())
    }

    /// A person's shell 10 with their Claude Code 20 in front, a job in the
    /// background and one that was stopped; what the agent runs for itself and
    /// what it left running; a browser it opened; and another's Terminal.
    fn persons() -> Processes {
        computer(&[
            (10, 1, 10, 10, "zsh"),
            (20, 10, 20, 10, "claude"),
            (21, 20, 20, 10, "node"),
            (30, 10, 30, 10, "npm"),
            (31, 30, 30, 10, "node"),
            (40, 10, 40, 10, "sh"),
            (41, 40, 40, 10, "vim"),
            (60, 20, 60, 60, "zsh"),
            (61, 60, 60, 60, "sh"),
            (62, 61, 60, 60, "cargo"),
            (63, 62, 60, 60, "rustc"),
            (70, 20, 70, 70, "firefox"),
            (80, 1, 80, 80, "zsh"),
            (81, 80, 81, 80, "codex"),
        ])
    }

    #[test]
    fn the_other_jobs_of_its_shell_are_named_once_each_and_nothing_of_its_own() {
        assert_eq!(persons().jobs(far(10), far(20)), ["npm", "vim"]);
        assert_eq!(persons().jobs(far(80), far(81)), Vec::<String>::new());
    }

    #[test]
    fn a_command_is_named_by_what_its_shell_runs() {
        let all = persons();
        assert_eq!(all.runs_in(far(60)).as_deref(), Some("cargo"));
        assert_eq!(all.runs_in(far(21)).as_deref(), Some("node"));
        assert_eq!(computer(&[(60, 1, 60, 60, "zsh")]).runs_in(far(60)), None);
        // As its line has it, where its process is told by nobody.
        assert_eq!(named("/opt/bin/pnpm dev").as_deref(), Some("pnpm"));
        assert_eq!((named("bash -lc 'pnpm dev'"), named("")), (None, None));
    }

    /// The agent first, which waking waits for.
    #[test]
    fn all_that_ends_with_it_is_counted_also_in_a_session_of_its_own() {
        let its = persons().of_terminal(far(10), far(20), &[]);
        let mut wanted = vec![20, 10, 21, 30, 31, 40, 41, 60, 61, 62, 63];
        // A Mac tells nobody how the one speaks with the other.
        wanted.extend(cfg!(target_os = "macos").then_some(70));
        assert_eq!(its[0], far(20));
        let (mut its, mut wanted): (Vec<Pid>, Vec<Pid>) = (its, wanted.into_iter().map(far).collect());
        its.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(its, wanted);
        // What a Codex left running is, wherever that is, and once.
        let its = persons().of_terminal(far(10), far(20), &[far(70)]);
        assert_eq!(its.iter().filter(|pid| **pid == far(70)).count(), 1);
    }

    #[test]
    fn a_server_that_other_conversations_use_goes_on() {
        let words = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
        for line in ["/usr/bin/codex app-server --listen unix", "opencode serve --port 0"] {
            assert!(for_others(&words(line)), "{line}");
        }
        for line in ["codex resume 7", "opencode --session 7", "node server.js", "claude mcp serve", "npm run serve"] {
            assert!(!for_others(&words(line)), "{line}");
        }
    }
}
