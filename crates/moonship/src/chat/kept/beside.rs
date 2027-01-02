//! The program beside the Core that keeps the files of agents at work in
//! Terminals (`moonship chat keep`). The Core tells it, a line of JSON each,
//! when the agent of a Terminal begins to work and when it rests again, and
//! it keeps the files then, each folder on a thread of its own and behind
//! whatever else the computer does: of a project with several repositories
//! that is one for each. No agent waits for it: where the files
//! were kept only once the work had begun, the times the system keeps of
//! every file, which no program sets, tell which of them changed by then.
//!
//! The Core starts it with the first agent that works and lets it go some
//! minutes after the last. It ends by itself once it did what it was told,
//! also as its Core ends or becomes a newer version: the next one waits for
//! that and goes on with what is kept.

use super::{Held, Part, Stretch, change, name, parts, read, real};
use crate::chat::checkpoint::{Repo, TOO_MANY, Taken};
use crate::chat::js::{J, now_ms};
use crate::chat::turns::{CHANGED, NO_GIT, NOT_YET, unread};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// How long after an agent changed its first file the Core may hear that it
/// works, in milliseconds.
const EARLY: f64 = 300.0;
/// Files looked at this long after work began, at the latest, are the files
/// before it but for those that changed meanwhile, each of which is named:
/// an agent first has an answer to wait for. Looked at later, with any
/// changed, they are not.
const SOON: f64 = 2_000.0;
/// No more files are named of one stretch that cannot be told apart: past
/// that none of it can.
const UNSURE_MOST: usize = 200;
/// After two looks in a row that took this long, a folder rests from them.
const SLOW: Duration = Duration::from_secs(5);
const SLOW_REST: Duration = Duration::from_secs(5 * 60);
/// How long this one waits for the one before it to end, at most.
const BEFORE_MOST: Duration = Duration::from_secs(60);
/// How long before work begins its files may have been looked at for it: as
/// long as a message waits for them, and then for its agent.
const HELD_BEFORE: f64 = 10_000.0;

/// What the Core tells of a Terminal.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Told {
    pub terminal: u32,
    /// Since when it is so, in milliseconds since 1970.
    pub at: f64,
    /// Whether its agent works, also where it asks something in the middle
    /// of that.
    pub works: bool,
    /// Told as it came to be so; else it was so by the time it was looked at.
    pub fresh: bool,
    /// The agent whose files are kept and its conversation, which may be
    /// told later, also once it rests. None of a chat's, which keeps its
    /// own, a Helper's or another agent's: those only work beside it.
    pub agent: String,
    pub session: String,
    pub folder: String,
    /// The Terminals it was opened from, one by the other.
    pub of: Vec<u32>,
}

impl Told {
    pub fn line(&self) -> String {
        let of = J::Arr(self.of.iter().map(|&id| J::from(f64::from(id))).collect());
        J::obj()
            .with("terminal", f64::from(self.terminal))
            .with("at", self.at)
            .with("works", self.works)
            .with("fresh", self.fresh)
            .with("agent", self.agent.as_str())
            .with("session", self.session.as_str())
            .with("folder", self.folder.as_str())
            .with("of", of)
            .text()
    }

    fn of(line: &str) -> Option<Told> {
        let told = J::parse(line)?;
        let text = |key: &str| told.str(key).unwrap_or_default().to_owned();
        let of = told.arr("of").iter().filter_map(J::as_num).map(|id| id as u32).collect();
        Some(Told { terminal: told.num("terminal")? as u32, at: told.num("at")?, works: told.flag("works"), fresh: told.flag("fresh"), agent: text("agent"), session: text("session"), folder: text("folder"), of })
    }
}

/// An agent at work, with the folders whose files it may change: its own, and
/// those of the other repositories of its project.
struct Work {
    told: Told,
    folders: Vec<String>,
}

/// In which of `folders` another agent than the one in Terminal `own` worked
/// between `since` and `until`, in milliseconds since 1970, as this computer's
/// Core remembers it. Not known (an error) where it cannot be asked.
#[cfg(not(test))]
pub fn others_worked(own: u32, since: f64, until: f64, folders: &[String]) -> Result<Vec<bool>, ()> {
    Ok(among(worked(since)?, own, until, folders))
}

/// The same of those `worked` tells, by the rule for two agents in Terminals:
/// one that began only after `until` did nothing by then.
fn among(worked: Vec<Told>, own: u32, until: f64, folders: &[String]) -> Vec<bool> {
    let own = Work { told: Told { terminal: own, ..Told::default() }, folders: Vec::new() };
    let others: Vec<Work> = worked.into_iter().filter(|told| told.terminal != own.told.terminal && !(told.works && told.at > until)).map(|told| Work::of(told).0).collect();
    folders.iter().map(|folder| others.iter().any(|other| own.beside(folder, other))).collect()
}

/// Who worked in a Terminal after `since`, as the Core tells it: asked again
/// for two seconds, as a newer one may be taking its place.
#[cfg(not(test))]
fn worked(since: f64) -> Result<Vec<Told>, ()> {
    use crate::sys::Waits as _;
    use crate::wire::{MAX_FRAME, Reply, Request, receive, send};
    const MOST: Duration = Duration::from_secs(2);
    let ask = Request::List(vec!["worked".into(), format!("{:.0}", since.floor())]).encode();
    let until = Instant::now() + MOST;
    loop {
        let answer = crate::cli::local_connection(false).ok().flatten().and_then(|mut core| {
            core.writes_within(Some(MOST)).and_then(|()| core.reads_within(Some(MOST))).ok()?;
            send(&mut core, &ask).ok()?;
            Reply::decode(&receive(&mut core, MAX_FRAME).ok()?)
        });
        match answer {
            Some(Reply::Text { text }) => return text.lines().map(|line| Told::of(line).ok_or(())).collect(),
            Some(_) => return Err(()),
            None if Instant::now() >= until => return Err(()),
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

impl Work {
    /// What the agent of `told` works in, as the disk names it, with the
    /// repositories that makes.
    fn of(mut told: Told) -> (Work, Vec<Part>) {
        let parts = parts(&told.folder);
        if let Some(folder) = real(Path::new(&told.folder)) {
            told.folder = folder;
        }
        (Work { folders: parts.iter().map(|part| part.folder.clone()).collect(), told }, parts)
    }

    /// Whether `other`, at work at the same time, is another agent to it in
    /// `folder` of its own: not one it opened itself, for its own work.
    fn beside(&self, folder: &str, other: &Work) -> bool {
        let inside = |a: &str, b: &str| a == b || a.strip_prefix(b.trim_end_matches('/')).is_some_and(|rest| rest.starts_with('/'));
        let mut at = std::iter::once(&other.told.folder).chain(&other.folders);
        self.told.terminal != other.told.terminal && !other.told.of.contains(&self.told.terminal) && at.any(|at| inside(folder, at) || inside(at, folder))
    }
}

/// `moonship chat keep`: what the Core tells on standard input, until it
/// ends.
pub fn run() -> Result<(), String> {
    // In a process of its own, which nobody has to collect.
    if !crate::sys::fork_apart().map_err(|e| e.to_string())? {
        return Ok(());
    }
    if std::env::var_os("MOONSHIP_NO_CHECKPOINTS").is_some() {
        return Ok(());
    }
    crate::sys::behind();
    let _alone = wait_for_the_one_before();
    crate::chat::checkpoint::sweep_scratch();
    super::sweep();
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
    let mut beside = Beside::new(home);
    for line in std::io::BufRead::lines(std::io::stdin().lock()).map_while(Result::ok) {
        if let Some(told) = Told::of(&line) {
            beside.told(told);
        }
    }
    beside.end();
    Ok(())
}

/// Holds the place of the one program beside this Core, which the one before
/// has until it did all it was told.
fn wait_for_the_one_before() -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = crate::chat::host::socket_path("0").with_file_name("keep.lock");
    crate::chat::unsent::folder(path.parent()?).ok()?;
    let lock = std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(path).ok()?;
    let until = Instant::now() + BEFORE_MOST;
    while !crate::sys::try_lock(&lock).ok()? && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(50));
    }
    Some(lock)
}

/// Whether `folder` is in a repository, as far as is seen without Git.
pub(super) fn in_git(folder: &Path) -> bool {
    folder.ancestors().any(|at| at.join(".git").symlink_metadata().is_ok())
}

/// The agents at work, and a thread for each folder they work in.
struct Beside {
    home: Option<PathBuf>,
    /// Those at work, each in the folder it began in, as the disk names it.
    works: BTreeMap<u32, Work>,
    /// The folders of the last work in each Terminal whose conversation was
    /// not known by its end.
    unnamed: HashMap<u32, Vec<String>>,
    folders: HashMap<String, (Sender<Ask>, std::thread::JoinHandle<()>)>,
}

impl Beside {
    fn new(home: Option<PathBuf>) -> Beside {
        Beside { home, works: BTreeMap::new(), unnamed: HashMap::new(), folders: HashMap::new() }
    }

    fn told(&mut self, told: Told) {
        match (self.works.remove(&told.terminal), told.works) {
            (None, true) => self.begins(told),
            (Some(was), true) => self.goes_on(was, told),
            // Of one whose files are not kept here nothing began.
            (Some(was), false) if was.told.agent.is_empty() => {}
            (Some(Work { told: was, folders }), false) => {
                // Another conversation told in the same breath is the next.
                let (agent, session) = if was.session.is_empty() { (told.agent, told.session) } else { (was.agent, was.session) };
                for folder in &folders {
                    self.ask(folder, Ask::Rests { terminal: was.terminal, at: told.at, agent: agent.clone(), session: session.clone(), open: None });
                }
                if session.is_empty() {
                    self.unnamed.insert(was.terminal, folders);
                }
            }
            // At rest by the time it was looked at: work of it may have
            // begun before, and nobody heard its end.
            (None, false) if !told.fresh => {
                for open in left_open(&told).unwrap_or_default() {
                    self.ask(&open.folder.clone(), Ask::Rests { terminal: told.terminal, at: told.at, agent: told.agent.clone(), session: told.session.clone(), open: Some(open) });
                }
            }
            (None, false) => {
                for folder in self.unnamed.remove(&told.terminal).unwrap_or_default() {
                    self.ask(&folder, Ask::Named { terminal: told.terminal, agent: told.agent.clone(), session: told.session.clone() });
                }
            }
        }
    }

    fn begins(&mut self, told: Told) {
        self.unnamed.remove(&told.terminal);
        let (work, parts) = Work::of(told);
        let theirs = |other: &Work| other.folders.iter().filter(|folder| other.beside(folder, &work)).map(|folder| (folder.clone(), other.told.terminal)).collect::<Vec<_>>();
        for (folder, terminal) in self.works.values().flat_map(theirs).collect::<Vec<_>>() {
            self.ask(&folder, Ask::Shared { terminal });
        }
        if !work.told.agent.is_empty() {
            let open = if work.told.fresh { Vec::new() } else { left_open(&work.told).unwrap_or_default() };
            let goes_on = open.iter().any(|open| open.folder == parts[0].folder);
            for (n, part) in parts.into_iter().enumerate() {
                let which = if part.place.is_none() { Which::Alone } else if n == 0 { Which::Own } else { Which::Other };
                let open = open.iter().find(|open| goes_on && open.folder == part.folder).cloned();
                // One that joined in the middle of the work is kept from the
                // next on: nobody knows how its files were as this one began.
                if goes_on && open.is_none() || which == Which::Alone && !in_git(Path::new(&part.folder)) {
                    continue;
                }
                let shared = self.works.values().any(|other| work.beside(&part.folder, other));
                self.ask(&part.folder, Ask::Begins { told: work.told.clone(), which, shared, open });
            }
        }
        self.works.insert(work.told.terminal, work);
    }

    /// It works still: which agent's it is, or which conversation, may be
    /// told only now, or be another.
    fn goes_on(&mut self, was: Work, told: Told) {
        let Work { told: was, folders } = was;
        if was.agent.is_empty() && !told.agent.is_empty() {
            return self.begins(Told { at: was.at, ..told });
        }
        let named = !told.session.is_empty() && (&told.agent, &told.session) != (&was.agent, &was.session);
        if named {
            for folder in &folders {
                self.ask(folder, Ask::Named { terminal: was.terminal, agent: told.agent.clone(), session: told.session.clone() });
            }
        }
        let (agent, session) = if named { (told.agent, told.session) } else { (was.agent, was.session) };
        self.works.insert(was.terminal, Work { told: Told { agent, session, folder: was.folder, of: told.of, ..was }, folders });
    }

    fn ask(&mut self, folder: &str, ask: Ask) {
        let known = self.folders.contains_key(folder);
        // Only what begins there, or was left open there, is kept there.
        if !known && matches!(ask, Ask::Named { .. } | Ask::Shared { .. } | Ask::Rests { open: None, .. }) {
            return;
        }
        if !known {
            let (tell, asked) = channel();
            let (at, home) = (folder.to_owned(), self.home.clone());
            let Ok(thread) = std::thread::Builder::new().name("kept-files".into()).spawn(move || Folder::new(at, home).serve(&asked)) else { return };
            self.folders.insert(folder.to_owned(), (tell, thread));
        }
        if let Some((tell, _)) = self.folders.get(folder) {
            let _ = tell.send(ask);
        }
    }

    /// Everything told is done.
    fn end(self) {
        for (tell, thread) in self.folders.into_values() {
            drop(tell);
            let _ = thread.join();
        }
    }
}

/// The stretch of the conversation told of that nobody saw the end of, in
/// each repository it had; or why that cannot be told now.
pub fn left_open(told: &Told) -> Result<Vec<Stretch>, String> {
    if name(&told.agent, &told.session).is_none() { Ok(Vec::new()) } else { read(&told.agent, &told.session).map(|record| record.open(told.terminal)) }
}

/// Which of its project's repositories a folder is to an agent.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Which {
    /// The one there is.
    Alone,
    Own,
    Other,
}

/// What the thread of a folder is told.
#[derive(Debug)]
enum Ask {
    /// An agent began to work, or goes on with the stretch `open`.
    Begins { told: Told, which: Which, shared: bool, open: Option<Stretch> },
    /// It rests, or has since before it was looked at (`open`).
    Rests { terminal: u32, at: f64, agent: String, session: String, open: Option<Stretch> },
    /// The conversation it works in is known now, or is another one.
    Named { terminal: u32, agent: String, session: String },
    /// Another agent began beside it.
    Shared { terminal: u32 },
    /// A test waits until all told before is done.
    #[cfg(test)]
    Over(Sender<()>),
}

impl Ask {
    /// Whether the files are looked at for it.
    fn looks(&self) -> bool {
        match self {
            Ask::Begins { open, .. } => open.is_none(),
            Ask::Rests { .. } => true,
            Ask::Named { .. } | Ask::Shared { .. } => false,
            #[cfg(test)]
            Ask::Over(_) => false,
        }
    }
}

/// The files as they were looked at.
enum Look {
    /// No repository: nothing is kept, and nothing is said.
    None,
    /// They could not be kept, for this.
    Not(String),
    /// With when the look began.
    Taken(Taken, f64),
}

/// A stretch that goes on, or whose conversation is not known yet.
struct Open {
    /// The agent and its conversation, once that is known.
    of: Option<(String, String)>,
    stretch: Stretch,
    /// The files before it, where this program looked at them, and whether
    /// they are kept under the conversation's name.
    before: Option<Taken>,
    kept: bool,
    /// The files after it, until they are kept.
    after: Option<Taken>,
}

impl Open {
    /// What its checkpoints are kept under, once that is known.
    fn name(&self) -> Option<String> {
        self.of.as_ref().and_then(|(agent, session)| name(agent, session))
    }

    /// Has the files before it kept under that name.
    fn keep_before(&mut self, repo: Option<&Repo>) {
        let (Some(name), Some(taken)) = (self.name(), self.before.as_ref().filter(|_| !self.kept)) else { return };
        let kept = match repo {
            Some(repo) => repo.keep(&name, taken, &format!("before work in Terminal {}", self.stretch.terminal)),
            None => Err(NOT_YET.to_owned()),
        };
        (self.stretch.before, self.stretch.head, self.stretch.why) = match kept {
            Ok(()) => (Some(taken.tree.clone()), taken.head.clone(), None),
            Err(why) => (None, None, Some(why)),
        };
        self.kept = true;
    }

    /// Has the files after it kept too, and finds what it changed.
    fn keep_after(&mut self, repo: Option<&Repo>) {
        let (Some(repo), Some(name), Some(taken)) = (repo, self.name(), self.after.take()) else { return };
        let stretch = &mut self.stretch;
        if repo.keep(&name, &taken, &format!("after work in Terminal {}", stretch.terminal)).is_err() {
            return;
        }
        if let Some(before) = &stretch.before
            && let Ok(changed) = repo.turn(&name, before, stretch.head.as_deref(), &taken.tree, taken.head.as_deref(), (stretch.from / 1000.0) as u64)
        {
            stretch.base = (changed.from != *before).then_some(changed.from);
            stretch.counts = Some(changed.counts);
            stretch.file = changed.file;
        }
        (stretch.after, stretch.then) = (Some(taken.tree), taken.head);
    }

    /// Says what is known of it, for whoever reads the conversation; `off`
    /// is why no files are kept in its folder at all.
    fn put(&self, off: Option<&String>) {
        let Some((agent, session)) = &self.of else { return };
        let stretch = &self.stretch;
        let _ = change(agent, session, |record| {
            if !stretch.other {
                record.off = off.cloned();
            }
            // Kept for this message, not for one that waits.
            record.held.retain(|held| held.folder != stretch.folder || held.from > stretch.from);
            let all = record.list(stretch.other);
            match all.iter_mut().rev().find(|kept| kept.is(stretch)) {
                Some(kept) => *kept = stretch.clone(),
                None => all.push(stretch.clone()),
            }
        });
    }
}

/// What a thread keeps of its folder.
struct Folder {
    folder: String,
    home: Option<PathBuf>,
    repo: Option<Repo>,
    /// Why no files are kept here at all.
    off: Option<String>,
    open: HashMap<u32, Open>,
    /// When the last stretch of each Terminal ended.
    ended: HashMap<u32, f64>,
    /// The last look.
    last: Option<Taken>,
    slow: (u8, Option<Instant>),
}

/// What changed since a moment, as the last look found it.
struct Since {
    files: Vec<String>,
    /// Files nobody had kept yet may be gone since.
    blind: bool,
    /// When the last change before that moment was.
    still: f64,
}

fn time(ms: f64) -> (i64, i64) {
    let ms = ms.max(0.0);
    ((ms / 1000.0) as i64, ((ms % 1000.0) * 1e6) as i64)
}

impl Folder {
    fn new(folder: String, home: Option<PathBuf>) -> Folder {
        // No folder for temporary files: none are kept at all.
        let off = crate::chat::checkpoint::scratch_refused();
        Folder { folder, home, repo: None, off, open: HashMap::new(), ended: HashMap::new(), last: None, slow: (0, None) }
    }

    fn serve(mut self, asked: &Receiver<Ask>) {
        while let Ok(first) = asked.recv() {
            let mut asks = vec![first];
            asks.extend(asked.try_iter());
            self.settle(asks);
        }
    }

    /// What was told meanwhile is settled by one look at the files.
    fn settle(&mut self, asks: Vec<Ask>) {
        let look = if asks.iter().any(Ask::looks) { self.look() } else { Look::None };
        for ask in asks {
            match ask {
                Ask::Begins { told, which, shared, open } => self.begins(told, which, shared, open, &look),
                Ask::Rests { terminal, at, agent, session, open } => self.rests(terminal, at, (agent, session), open, &look),
                Ask::Named { terminal, agent, session } => self.named(terminal, agent, session),
                Ask::Shared { terminal } => self.shared(terminal),
                #[cfg(test)]
                Ask::Over(tell) => drop(tell.send(())),
            }
        }
        if let Look::Taken(taken, _) = look {
            self.last = Some(taken);
        }
    }

    fn look(&mut self) -> Look {
        if let Some(why) = &self.off {
            return Look::Not(why.clone());
        }
        if self.slow.0 >= 2 && self.slow.1.is_some_and(|at| at.elapsed() < SLOW_REST) {
            return Look::Not(NOT_YET.to_owned());
        }
        if self.repo.is_none() {
            match Repo::found(Path::new(&self.folder)) {
                Ok(None) => return Look::None,
                Err(why) => return Look::Not(unread(why)),
                Ok(Some(repo)) => match repo.keeps(self.home.as_deref()) {
                    Ok(()) => self.repo = Some(repo),
                    Err(why) => {
                        self.off = Some(why.clone());
                        return Look::Not(why);
                    }
                },
            }
        }
        let Some(repo) = &self.repo else { return Look::None };
        let (from, started) = (now_ms(), Instant::now());
        match repo.snapshot() {
            Ok(taken) => {
                self.slow = if started.elapsed() > SLOW { (self.slow.0.saturating_add(1), Some(Instant::now())) } else { (0, None) };
                Look::Taken(taken, from)
            }
            Err(why) => {
                if why == TOO_MANY {
                    self.off = Some(why.clone());
                }
                // Found anew the next time: it may be another by then.
                self.repo = None;
                Look::Not(why)
            }
        }
    }

    /// What changed since `at`, as `taken`, the look just taken, has it.
    fn since(&self, taken: &Taken, at: f64) -> Since {
        let Some(repo) = &self.repo else { return Since { files: Vec::new(), blind: true, still: 0.0 } };
        let told = repo.since(taken, time(at));
        let (mut files, mut blind) = (told.files, told.folders);
        // Files the look before had and this one has not: the person's index
        // tells of none it never had.
        if let Some(names) = self.last.as_ref().and_then(|last| repo.names(&last.tree, &taken.tree).ok()) {
            let gone: Vec<String> = names.into_iter().filter(|path| !repo.was_there(path)).collect();
            files.extend(repo.gone_since(&gone, time(at)));
            blind = false;
        }
        files.sort();
        files.dedup();
        Since { files, blind, still: told.still.0 as f64 * 1000.0 + told.still.1 as f64 / 1e6 }
    }

    fn begins(&mut self, told: Told, which: Which, shared: bool, open: Option<Stretch>, look: &Look) {
        let of = (!told.session.is_empty()).then(|| (told.agent.clone(), told.session.clone()));
        if let Some(stretch) = open {
            self.open.insert(told.terminal, Open { of, stretch, before: None, kept: true, after: None });
            if shared {
                self.shared(told.terminal);
            }
            return;
        }
        let mut stretch = Stretch { terminal: told.terminal, folder: self.folder.clone(), from: told.at, shared, other: which == Which::Other, ..Stretch::default() };
        let mut before = None;
        match look {
            Look::None if which == Which::Alone => return,
            Look::None => stretch.why = Some(NO_GIT.to_owned()),
            Look::Not(why) => stretch.why = Some(why.clone()),
            Look::Taken(taken, from) => {
                if !self.held(&told, taken, &mut stretch) {
                    let since = self.since(taken, (told.at - EARLY).max(self.ended.get(&told.terminal).copied().unwrap_or(0.0)));
                    let soon = *from <= told.at + SOON;
                    stretch.still = since.still;
                    if since.files.is_empty() && (soon || !since.blind) || soon && since.files.len() <= UNSURE_MOST {
                        (stretch.unsure, before) = (since.files, Some(taken.clone()));
                    } else {
                        stretch.why = Some(CHANGED.to_owned());
                    }
                }
            }
        }
        self.open.insert(told.terminal, Open { of, stretch, before, kept: false, after: None });
        self.write(told.terminal);
    }

    /// Takes the files its agent waited for as those before the work told
    /// of, where they were kept for it; whether they were. What changed from
    /// then until it began is unsure; what did after that, the agent did.
    fn held(&self, told: &Told, taken: &Taken, stretch: &mut Stretch) -> bool {
        if name(&told.agent, &told.session).is_none() {
            return false;
        }
        let Ok(record) = read(&told.agent, &told.session) else { return false };
        // This one may be kept already, by the thread of another folder.
        let last = record.stretches.iter().rev().find(|last| (last.terminal, last.from) != (told.terminal, told.at));
        let rested = last.map_or(0.0, |last| last.to.unwrap_or(last.from));
        let ahead = |held: &Held| held.folder == self.folder && held.from >= rested && (told.at - HELD_BEFORE..=told.at).contains(&held.from);
        let Some(held) = record.held.into_iter().find(ahead) else { return false };
        let since = self.since(taken, held.from);
        let later: HashSet<String> = self.since(taken, held.to.max(told.at - EARLY)).files.into_iter().collect();
        let unsure: Vec<String> = since.files.into_iter().filter(|path| !later.contains(path)).collect();
        if unsure.len() > UNSURE_MOST {
            return false;
        }
        (stretch.before, stretch.head, stretch.still, stretch.unsure) = (Some(held.tree), held.head, since.still, unsure);
        true
    }

    /// Keeps what is known of the stretch of `terminal`, once its
    /// conversation has a name.
    fn write(&mut self, terminal: u32) {
        if let Some(open) = self.open.get_mut(&terminal) {
            open.keep_before(self.repo.as_ref());
            open.put(self.off.as_ref());
        }
    }

    fn rests(&mut self, terminal: u32, at: f64, of: (String, String), left: Option<Stretch>, look: &Look) {
        let Some(mut open) = self.open.remove(&terminal).or_else(|| left.map(|stretch| Open { of: None, stretch, before: None, kept: true, after: None })) else { return };
        if open.of.is_none() && !of.1.is_empty() {
            open.of = Some(of);
        }
        let to = at.max(open.stretch.from);
        open.stretch.to = Some(to);
        if !open.stretch.other {
            open.stretch.branch = crate::chat::holds::branch(&open.stretch.folder);
        }
        self.ended.insert(terminal, to);
        if let Look::Taken(taken, _) = look {
            let since = self.since(taken, to);
            open.stretch.last = since.still;
            open.stretch.look = self.repo.as_ref().map(|repo| repo.look(taken, Some(time(to))));
            if since.files.len() <= UNSURE_MOST {
                let more: Vec<String> = since.files.into_iter().filter(|path| !open.stretch.unsure.contains(path)).collect();
                open.stretch.unsure.extend(more);
                open.after = Some(taken.clone());
            }
        }
        self.close(open);
    }

    /// Keeps what is known of a stretch that is over, once its conversation
    /// has a name.
    fn close(&mut self, mut open: Open) {
        if open.of.is_none() {
            self.open.insert(open.stretch.terminal, open);
            return;
        }
        open.keep_before(self.repo.as_ref());
        open.keep_after(self.repo.as_ref());
        open.put(self.off.as_ref());
    }

    /// The conversation of the work in `terminal`: told only now, or another
    /// one than before, which has it then.
    fn named(&mut self, terminal: u32, agent: String, session: String) {
        let Some(mut open) = self.open.remove(&terminal) else { return };
        let before = open.name();
        let was = open.of.replace((agent, session));
        if let Some((agent, session)) = was {
            let _ = change(&agent, &session, |record| record.list(open.stretch.other).retain(|kept| !kept.is(&open.stretch)));
            // Its files are kept under the new name as well: those this
            // program looked at again, else all the one before kept.
            open.kept = open.before.is_none();
            if let (true, Some(tree), Some(repo), Some(old), Some(new)) = (open.kept, &open.stretch.before, &self.repo, before, open.name()) {
                let _ = repo.share(&old, &new);
                if repo.record(&new, tree).is_none() {
                    (open.stretch.before, open.stretch.why) = (None, Some(NOT_YET.to_owned()));
                }
            }
        }
        if open.stretch.to.is_some() {
            return self.close(open);
        }
        self.open.insert(terminal, open);
        self.write(terminal);
    }

    fn shared(&mut self, terminal: u32) {
        let Some(open) = self.open.get_mut(&terminal) else { return };
        if !std::mem::replace(&mut open.stretch.shared, true) {
            self.write(terminal);
        }
    }
}

#[cfg(test)]
mod tests;
