//! A window may have several live Sidebars. Each subscription, reader
//! and writer holds its own immutable destination for its whole lifetime.
//! Switching which one is visible never redirects work already in flight.
//! All windows onto a computer have one way to it: what begins in one goes
//! on in another, and also once the first is closed.
use crate::sys::Waits as _;
use crate::{
    agents::Agent,
    bridge, cli, directory,
    models::{Choice, Model},
    runtime::Runtime,
    settings::Settings,
    wire::{self, Reply, Request},
};
use super::new_tab::Told;
use desktop::window::Waker;
use std::{
    collections::HashMap,
    io,
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

mod not_yet;
pub use not_yet::{Offers, Said, Why, none_came};

/// How often it is looked whether a full disk has room.
const ROOM: Duration = Duration::from_secs(1);

#[derive(Clone, Default)]
pub struct Connection(Arc<Inner>);

/// Equal is only what is the same way to a computer: one made anew to it is
/// another.
impl PartialEq for Connection {
    fn eq(&self, other: &Self) -> bool {
        self.same(other)
    }
}

/// What a profile's plan has left, as read last; whether it is being asked
/// now; and whether it is to be asked anew once that ends, since a fresh
/// reading was asked for meanwhile.
type Reading = (Option<Told>, bool, bool);

#[derive(Default)]
struct Inner {
    host: Option<bridge::Destination>,
    /// The name of a computer there is no way to: this is none, and says so.
    unreached: Option<String>,
    keeper: OnceLock<bridge::Keeper>,
    identity_lost: Mutex<Option<Instant>>,
    /// No Keeper could be begun as the App opened: the disk was full.
    no_room: AtomicBool,
    single: bool,
    ready: AtomicBool,
    interruptions: AtomicU64,
    synced: AtomicBool,
    retired: AtomicBool,
    programs: OnceLock<Vec<String>>,
    /// What a new workspace was last opened with on this computer: no agent
    /// is the shell.
    program: Mutex<Option<String>>,
    /// Each agent's models, asked for once in the window's life: none
    /// while they are asked for. And the one chosen for each agent, with
    /// its effort.
    models: Mutex<HashMap<String, Option<Arc<Vec<Model>>>>>,
    chosen: Mutex<HashMap<String, Choice>>,
    /// What each profile's plan has left, as read last, by its id.
    readings: Mutex<HashMap<String, Reading>>,
    /// When each reading was made, as its computer told it, in seconds
    /// since 1970: none where it did not say.
    read: Mutex<HashMap<String, u64>>,
    /// Who is signed in where each profile's reading was made, as its agent's
    /// own program told it with that reading: kept in memory, beside it.
    accounts: Mutex<HashMap<String, String>>,
    /// When the login of each ends, where its computer told it.
    ends: Mutex<HashMap<String, u64>>,
    /// The profiles whose last ask could not be read where a reading stood
    /// before, which stays, dimmed, with when that ask was: by id (0.31).
    failed: Mutex<HashMap<String, u64>>,
    /// The same of each profile's version.
    versions: Mutex<HashMap<String, Versioned>>,
    /// The windows that hear its Sidebar.
    lines: Mutex<Vec<Hearing>>,
    /// Since when its Sidebar has been lost, after it was heard once.
    lost: Mutex<Option<Instant>>,
    /// What keeps its Core from this way to it, and what came of that.
    not_yet: Arc<not_yet::NotYet>,
}

/// How many windows ever heard a Sidebar: none has the number of one that
/// ended, whose thread may still be on its way to the computer.
static BEGUN: AtomicU64 = AtomicU64::new(0);

/// How one window hears the Sidebar of a computer.
struct Hearing {
    line: u64,
    waker: Waker,
    /// The stream it is told on, and whether it was told there yet.
    reader: Option<UnixStream>,
    heard: bool,
}

/// What a window hears a computer's Sidebar by. The way to the computer goes
/// on without it, for the other windows and for what was begun in this one.
#[derive(Clone)]
pub struct Line {
    pub route: Connection,
    pub waker: Waker,
    number: u64,
}

/// Something that is only read from a computer. Where a lost line cut it off
/// it is asked for again by itself, once on each line there is after that one.
/// What changes something there never is.
#[derive(Default)]
pub struct Retry {
    asked: Option<(Connection, u64)>,
    cut: bool,
}

impl Retry {
    /// It is asked for now.
    pub fn asks(&mut self, of: &Connection) {
        (self.asked, self.cut) = (of.on_line(), false);
    }
    /// It did not come, as what a line that is lost was to bring.
    pub fn cut(&mut self) {
        self.cut = true;
    }
    /// Whether it is to be asked for again: the computer is there, on
    /// another line.
    pub fn due(&self, of: &Connection) -> bool {
        self.cut && of.on_line().is_some_and(|line| self.asked.as_ref() != Some(&line))
    }
}

/// A profile's version as read last, and how it is being asked.
#[derive(Default)]
struct Versioned {
    told: Option<crate::versions::Told>,
    asking: bool,
    /// Asked again while it was asked, and whether anew: asked once more
    /// when that ends.
    again: Option<bool>,
    /// When the last ask that ended began.
    ended: Option<Instant>,
}

impl Connection {
    pub fn new(host: Option<bridge::Destination>, single: bool) -> Self {
        let this = Self(Arc::new(Inner {
            not_yet: not_yet::of(host.as_ref()),
            host,
            single,
            ..Default::default()
        }));
        if this.remote() && !single {
            let route = this.clone();
            std::thread::spawn(move || {
                let Some(names) = route.agent_names() else {
                    return;
                };
                let _ = route.0.programs.set(names);
            });
        }
        this
    }
    /// What stands for the way to a computer that is not reached: it is
    /// called as that is, and nothing asked over it goes anywhere.
    pub fn unreached(name: &str) -> Self {
        let this = Self(Arc::new(Inner { unreached: Some(name.to_owned()), single: true, ..Default::default() }));
        this.0.synced.store(true, Ordering::Release);
        this.retire();
        this
    }
    /// Whether this is no way at all.
    pub fn leads_nowhere(&self) -> bool {
        self.0.unreached.is_some()
    }
    /// Whether both lead to one computer over one line, or both to none that
    /// is reached.
    pub fn leads_as(&self, other: &Self) -> bool {
        self.same(other) || self.leads_nowhere() && other.leads_nowhere() && self.name() == other.name()
    }
    pub fn host(&self) -> Option<&bridge::Destination> {
        self.0.host.as_ref()
    }
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn name(&self) -> &str {
        self.0.unreached.as_deref().or_else(|| Some(&self.host()?.name)).unwrap_or("local")
    }
    pub fn remote(&self) -> bool {
        self.host().is_some() || self.name() != "local"
    }
    pub fn stream(&self, start: bool) -> io::Result<UnixStream> {
        self.try_stream(start, || {})
    }

    fn try_stream(&self, start: bool, unverified: impl FnOnce()) -> io::Result<UnixStream> {
        if self.0.retired.load(Ordering::Acquire) {
            return Err(io::Error::other("computer removed"));
        }
        if let Some(remote) = self.host() {
            return remote.stream();
        }
        // The next one numbers its Terminals anew, and is another way.
        if self.ended() {
            return Err(io::Error::other("the Keeper has ended"));
        }
        let stream = cli::local_connection(start)?.ok_or_else(no_core)?;
        let keeper = match bridge::Keeper::current() {
            Ok(keeper) => keeper,
            Err(e) => {
                unverified();
                let mut lost = self.0.identity_lost.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if lost.is_none() {
                    *lost = Some(Instant::now());
                    eprintln!("moonship window: cannot verify keeper.pid: {e}");
                }
                return Err(e);
            }
        };
        self.0.identity_lost.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        if *self.0.keeper.get_or_init(|| keeper) != keeper {
            self.retire();
            return Err(io::Error::other("local Keeper changed"));
        }
        Ok(stream)
    }
    // Keep temporary verification failures out of persistent operation
    // errors. The window displays one live explanation for this route.
    pub fn unreachable(&self) -> String {
        if self.identity_notice().is_some() {
            return String::new();
        }
        self.says_why_not().unwrap_or_else(|| if self.remote() { "Cannot reach this computer.".into() } else { Said::Why(Why::Silent).to_string() })
    }

    /// The Keeper that its Terminals have their numbers from. Under another
    /// one each has another number.
    pub fn numbered_by(&self) -> String {
        match (self.host(), self.0.keeper.get()) {
            (Some(host), _) => host.epoch().to_owned(),
            (None, Some(keeper)) => format!("{} {}", keeper.pid, keeper.started),
            (None, None) => String::new(),
        }
    }

    /// Whether it is this very Keeper that the way leads to: not as long as
    /// either is unknown.
    pub fn leads_to(&self, keeper: Option<bridge::Keeper>) -> bool {
        keeper.is_some() && self.0.keeper.get().copied() == keeper
    }

    /// Whether this computer's Keeper that this way leads to has ended, and
    /// every program in its Terminals with it.
    pub fn ended(&self) -> bool {
        !self.remote() && self.0.keeper.get().is_some_and(|keeper| !keeper.lives())
    }

    /// Whether it was killed, and not shut down.
    pub fn killed(&self) -> bool {
        self.ended() && self.0.keeper.get().is_some_and(|keeper| bridge::Keeper::named().is_ok_and(|pid| pid == keeper.pid))
    }

    pub fn identity_notice(&self) -> Option<String> {
        let mut lost = self.0.identity_lost.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let since = (*lost)?;
        // Of one that ended nothing goes on: the window says that otherwise.
        if self.ended() || bridge::Keeper::current().is_ok_and(|k| self.0.keeper.get().is_none_or(|pin| *pin == k)) {
            *lost = None;
            return None;
        }
        let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
        // One that began on a full disk could not write down which it is.
        if Runtime::locate().is_full() {
            return Some(format!("The disk of {here} is full. Make room on it, and Moonship goes on by itself."));
        }
        let mut text = format!("Moonship lost touch with its background program on {here}. Reconnecting…");
        if since.elapsed() > Duration::from_secs(10) && !self.no_room() {
            text.push_str(" If this stays, quit Moonship and open it again: your Terminals keep running.");
        }
        Some(text)
    }

    pub fn outdated(&self) -> bool {
        self.0.retired.load(Ordering::Acquire)
            || self.0.keeper.get().is_some_and(|k| bridge::Keeper::current().is_ok_and(|now| now != *k))
            || self.host().is_some_and(|host| host.state() == "restarted")
    }
    /// The disk has no room for a Keeper as the App opens. The window says so,
    /// and one is begun as soon as there is.
    fn wait_for_room(&self) {
        self.0.no_room.store(true, Ordering::Release);
        self.0.identity_lost.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_with(Instant::now);
    }
    /// There is, and a Keeper: what waited for that begins too.
    fn has_room(&self) {
        if self.0.no_room.swap(false, Ordering::AcqRel) {
            bridge::renew();
        }
    }
    pub fn no_room(&self) -> bool {
        self.0.no_room.load(Ordering::Acquire)
    }
    /// The next line to its Core, as often as it takes: no computer is given
    /// up because it was away for long. None once nobody wants it, or where
    /// its Keeper ended.
    pub fn reconnect(&self, wanted: impl Fn() -> bool) -> Option<UnixStream> {
        let (since, mut delay) = (Instant::now(), Duration::from_millis(50));
        while wanted() && !self.retired() {
            // The App opens still, and no list is shown without the tabs.
            if self.awaits_tabs() {
                continue;
            }
            let since = self.lost_since().unwrap_or(since);
            // Its Keeper is given a while in there to make its place again,
            // and whoever waits is to read of it meanwhile.
            if !self.remote() && !Runtime::locate().socket().exists() {
                self.missed(&no_core(), since);
            }
            let mut unverified = false;
            let missing = match self.try_stream(false, || unverified = true) {
                Ok(stream) => return Some(stream),
                Err(e) => e,
            };
            // A connected socket with an unreadable identity is not a new
            // generation. Send nothing and keep the original pin for retry.
            if unverified {
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            if self.ended() {
                // A window with a list lets go of it itself, once what was
                // written there is put aside.
                if self.0.single {
                    self.retire();
                }
                return None;
            }
            self.missed(&missing, since);
            std::thread::sleep(delay);
            delay = (2 * delay).min(Duration::from_millis(if self.remote() { 500 } else { 1000 }));
        }
        None
    }
    /// Another window hears its Sidebar from now on: `waker` is that one's.
    pub fn line(&self, waker: &Waker) -> Line {
        let number = BEGUN.fetch_add(1, Ordering::AcqRel);
        self.lines().push(Hearing { line: number, waker: waker.clone(), reader: None, heard: false });
        self.0.not_yet.told_to(number, waker);
        Line { route: self.clone(), number, waker: waker.clone() }
    }
    fn lines(&self) -> MutexGuard<'_, Vec<Hearing>> {
        self.0.lines.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    /// Something came that was asked of it once for all its windows, by the
    /// window of `asked`.
    fn wake(&self, asked: &Waker) {
        asked.wake();
        self.lines().iter().for_each(|line| line.waker.wake());
    }
    pub fn retired(&self) -> bool {
        self.0.retired.load(Ordering::Acquire)
    }
    pub fn retire(&self) {
        self.0.retired.store(true, Ordering::Release);
        self.0.ready.store(false, Ordering::Release);
        for reader in self.lines().iter_mut().filter_map(|line| line.reader.take()) {
            let _ = reader.shutdown(Shutdown::Both);
        }
    }
    pub fn interruptions(&self) -> u64 {
        self.0.interruptions.load(Ordering::Acquire)
    }
    pub fn follow(&self, ready: bool) {
        self.heard(ready, !ready);
    }
    /// Whether its Sidebar is heard now, and whether a stream of it broke.
    fn heard(&self, now: bool, broke: bool) {
        let mut lost = self.0.lost.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *lost = if now { None } else { Some(lost.unwrap_or_else(Instant::now)) };
        drop(lost);
        if now {
            self.0.synced.store(true, Ordering::Release);
        }
        self.0.ready.store(now, Ordering::Release);
        if now {
            self.answers();
        }
        if broke {
            self.0.interruptions.fetch_add(1, Ordering::AcqRel);
        }
    }
    pub fn screen_ready(&self, ready: bool) {
        if self.0.single && self.remote() {
            self.follow(ready);
        }
    }
    fn lost_since(&self) -> Option<Instant> {
        *self.0.lost.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    /// Whether its list is heard, or was not lost as far as is known.
    pub fn hears(&self) -> bool {
        self.0.ready.load(Ordering::Acquire)
    }
    /// Stale, and for longer than `grace` since its Sidebar was lost: a
    /// reconnect that takes less is not worth telling.
    pub fn stale_for(&self, grace: std::time::Duration) -> bool {
        self.stale() && self.0.lost.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_none_or(|since| since.elapsed() >= grace)
    }
    pub fn stale(&self) -> bool {
        (self.remote() || self.0.synced.load(Ordering::Acquire)) && !self.0.ready.load(Ordering::Acquire)
    }
    /// Its Keeper ended, and no list comes by it any more. It is lost from then
    /// on also where none had come yet, as in an App that just opens.
    pub fn comes_no_more(&self) {
        self.0.synced.store(true, Ordering::Release);
    }
    pub fn disconnected(&self) -> bool {
        self.stale() && self.0.synced.load(Ordering::Acquire)
    }
    /// The line it is reached on now, another one after each break: none
    /// while it is away.
    fn on_line(&self) -> Option<(Connection, u64)> {
        // In this order: a break between the two leaves none, or the line
        // that broke, and never the next one.
        let line = (self.clone(), self.interruptions());
        (!self.stale() && !self.retired()).then_some(line)
    }
    pub fn shell(&self, settings: &Settings) -> (Vec<String>, String, Vec<String>) {
        if self.remote() { Default::default() } else { cli::local_shell(settings) }
    }
    /// The Moonship there that the connection ends at.
    pub fn ends_at(&self) -> Option<crate::update::Version> {
        self.host().and_then(bridge::Destination::version)
    }
    /// Whether the computer's Moonship was updated while it was connected: the
    /// connection, which still ends at the one before, begins anew by itself.
    pub fn goes_over(&self) -> bool {
        let Some(ends_at) = self.ends_at() else { return false };
        let core = || {
            let mut stream = self.stream(false).ok()?;
            stream.reads_within(Some(Duration::from_secs(5))).ok()?;
            match cli::exchange(&mut stream, &Request::CoreVersion).ok()? {
                Reply::Text { text } => crate::before::said(&text),
                _ => None,
            }
        };
        core().is_some_and(|core| core > ends_at)
    }
    fn agent_names(&self) -> Option<Vec<String>> {
        let mut stream = self.stream(false).ok()?;
        stream.reads_within(Some(Duration::from_secs(10))).ok()?;
        wire::send(&mut stream, &Request::Programs.encode()).ok()?;
        let Reply::Text { text } = Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).ok()?)? else {
            return None;
        };
        Some(
            directory::decode_programs(&text)
                .ok()?
                .into_iter()
                .filter(|(_, s)| *s == "available")
                .map(|(name, _)| name)
                .collect(),
        )
    }
    pub fn remember_program(&self, agent: &str) {
        *self.0.program.lock().unwrap() = Some(agent.to_owned());
    }
    pub fn last_program(&self) -> Option<String> {
        self.0.program.lock().unwrap().clone()
    }
    /// Asks this computer for the models of these agents, those not asked
    /// for yet, each on its own: what comes wakes the window.
    pub fn ask_models(&self, agents: &[String], waker: &Waker) {
        for agent in agents.iter().filter(|agent| crate::models::asked(agent)) {
            {
                let mut models = self.0.models.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                if models.contains_key(agent) {
                    continue;
                }
                models.insert(agent.clone(), None);
            }
            let (route, agent, waker) = (self.clone(), agent.clone(), waker.clone());
            let _ = std::thread::Builder::new().name("models".into()).spawn(move || {
                match route.models_of(&agent) {
                    Some(models) => route.listed(&agent, models),
                    // Asked again with the next card.
                    None => drop(route.0.models.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&agent)),
                }
                route.wake(&waker);
            });
        }
    }
    /// The models the agent lists on this computer: there, as a phone asks
    /// for them, or here.
    fn models_of(&self, agent: &str) -> Option<Vec<Model>> {
        if !self.remote() {
            return Some(crate::models::discover(agent).models);
        }
        let mut stream = self.stream(false).ok()?;
        stream.reads_within(Some(Duration::from_secs(20))).ok()?;
        wire::send(&mut stream, &Request::Models { agent: agent.to_owned() }.encode()).ok()?;
        let Reply::Text { text } = Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).ok()?)? else {
            return None;
        };
        Some(crate::models::decode(&text).models)
    }
    pub fn listed(&self, agent: &str, models: Vec<Model>) {
        self.0.models.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(agent.to_owned(), Some(Arc::new(models)));
    }
    /// The agent's models, once they are known.
    /// Whether the agent's models are being asked of the computer now.
    pub fn asking_models(&self, agent: &str) -> bool {
        self.0.models.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(agent).is_some_and(Option::is_none)
    }
    pub fn models(&self, agent: &str) -> Option<Arc<Vec<Model>>> {
        self.0.models.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(agent).cloned().flatten()
    }
    pub fn choose(&self, agent: &str, choice: Choice) {
        self.0.chosen.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(agent.to_owned(), choice);
    }
    /// The model and effort chosen for the agent, as long as its list has
    /// them: one that is gone is as set again.
    pub fn chosen(&self, agent: &str) -> Choice {
        let kept = self.0.chosen.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(agent).cloned().unwrap_or_default();
        let Some(model) = self.models(agent).and_then(|models| models.iter().find(|m| m.id == kept.model).cloned()) else { return Choice::default() };
        let effort = if model.efforts.contains(&kept.effort) { kept.effort } else { String::new() };
        Choice { model: model.id, effort, ..Default::default() }
    }
    /// What the agent is told at its start: Antigravity names each level
    /// of a model as a model of its own, as its list has them.
    pub fn told(&self, agent: &str) -> Choice {
        let chosen = self.chosen(agent);
        if agent != directory::ANTIGRAVITY || chosen.model.is_empty() {
            return chosen;
        }
        let Some(model) = self.models(agent).and_then(|models| models.iter().find(|m| m.id == chosen.model).cloned()) else { return chosen };
        let level = [chosen.effort, model.default].into_iter().chain(model.efforts.first().cloned()).find(|level| !level.is_empty());
        match level {
            Some(level) => Choice { model: format!("{}-{level}", model.id), effort: level, ..Default::default() },
            None => Choice { model: model.id, effort: String::new(), ..Default::default() },
        }
    }
    /// Asks this computer what the plans of these profiles have left, of
    /// each that is not being asked already, each on its own: what comes
    /// wakes the window. What was read last stays until then. With
    /// `fresh`, none read before is told again.
    pub fn ask_usage(&self, profiles: &[String], waker: &Waker, fresh: bool) {
        for profile in profiles {
            {
                let mut readings = self.0.readings.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let reading = readings.entry(profile.clone()).or_default();
                // One asked fresh is never told what began before it.
                if reading.1 {
                    reading.2 |= fresh;
                    continue;
                }
                reading.1 = true;
            }
            let (route, asked_of, waker) = (self.clone(), profile.clone(), waker.clone());
            let asked = std::thread::Builder::new().name("usage".into()).spawn(move || {
                super::new_tab::learn_offset();
                let mut fresh = fresh;
                loop {
                    let answer = route.usage_of(&asked_of, fresh);
                    let told = answer.as_deref().and_then(super::new_tab::told);
                    let parsed = answer.as_deref().and_then(crate::chat::js::J::parse);
                    let read = parsed.as_ref().and_then(|answer| answer.num("read")).filter(|read| read.is_finite() && *read > 0.0);
                    let who = parsed.as_ref().and_then(|answer| answer.str("account")).unwrap_or_default().to_owned();
                    let ends = parsed.as_ref().and_then(|answer| answer.num("until")).filter(|until| until.is_finite() && *until > 0.0);
                    let mut readings = route.0.readings.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let reading = readings.entry(asked_of.clone()).or_default();
                    // A reading that failed where one stood leaves it,
                    // said to be the last (0.31): here, or as its computer
                    // kept it and says when it failed (0.56.1).
                    let failed = matches!(told, Some(Told::Problem(crate::usage::Problem::Failed(_)))) && matches!(reading.0, Some(Told::Left(..)));
                    let since = parsed.as_ref().and_then(|answer| answer.num("failed")).map(|at| at as u64).or_else(|| failed.then(crate::core::seconds));
                    match since {
                        Some(at) => drop(route.0.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(asked_of.clone(), at)),
                        None if told.is_some() => drop(route.0.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&asked_of)),
                        None => {}
                    }
                    // What could not be read leaves what was.
                    if told.is_some() && !failed {
                        reading.0 = told;
                        let mut accounts = route.0.accounts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        match who.is_empty() {
                            true => drop(accounts.remove(&asked_of)),
                            false => drop(accounts.insert(asked_of.clone(), who)),
                        }
                        drop(accounts);
                        let mut until = route.0.ends.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        match ends {
                            Some(at) => drop(until.insert(asked_of.clone(), at as u64)),
                            None => drop(until.remove(&asked_of)),
                        }
                        drop(until);
                        let mut kept = route.0.read.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        match read {
                            Some(read) => drop(kept.insert(asked_of.clone(), read as u64)),
                            None => drop(kept.remove(&asked_of)),
                        }
                    }
                    let again = std::mem::take(&mut reading.2);
                    reading.1 = again;
                    drop(readings);
                    route.wake(&waker);
                    if !again {
                        break;
                    }
                    fresh = true;
                }
            });
            if asked.is_err() {
                let mut readings = self.0.readings.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let reading = readings.entry(profile.clone()).or_default();
                (reading.1, reading.2) = (false, false);
            }
        }
    }
    /// What a profile's plan has left, here as `usage::of` tells it, there
    /// on a stream of its own, as models are asked: an earlier computer
    /// answers with an error or ends the talk.
    fn usage_of(&self, profile: &str, fresh: bool) -> Option<String> {
        if !self.remote() {
            return crate::usage::of(profile, fresh).ok();
        }
        let mut stream = self.stream(false).ok()?;
        stream.reads_within(Some(Duration::from_secs(40))).ok()?;
        wire::send(&mut stream, &Request::Usage { profile: profile.to_owned(), fresh }.encode()).ok()?;
        match Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).ok()?)? {
            Reply::Text { text } => Some(text),
            _ => None,
        }
    }
    /// When the last ask of the profile's plan failed while an older
    /// reading stands, in seconds since 1970.
    pub fn failed_at(&self, profile: &str) -> Option<u64> {
        self.0.failed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).copied()
    }
    /// What the profile's plan has left, as read last.
    pub fn reading(&self, profile: &str) -> Option<Told> {
        self.0.readings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).and_then(|reading| reading.0.clone())
    }
    /// Who is signed in where the profile's last reading was made, where its
    /// agent's program told it: shown in this window, and kept nowhere.
    pub fn account(&self, profile: &str) -> Option<String> {
        self.0.accounts.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).cloned()
    }
    /// The same of a profile that may share its reading with another: the
    /// address, or nothing where it is not known.
    pub fn who(&self, profile: &super::new_tab::Profile) -> String {
        [&profile.id, &profile.usage_of].into_iter().find_map(|id| self.account(id).filter(|who| !who.is_empty())).unwrap_or_default()
    }
    /// When the login ends that the profile's last reading was made with,
    /// where its agent's program told it, in seconds since 1970.
    pub fn login_ends(&self, profile: &str) -> Option<u64> {
        self.0.ends.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).copied()
    }
    /// Keeps who is signed in for a profile as a reading would tell it: for
    /// the page's tests.
    #[cfg(test)]
    pub fn keep_account(&self, profile: &str, who: &str) {
        self.0.accounts.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(profile.to_owned(), who.to_owned());
    }
    /// The same of when its login ends.
    #[cfg(test)]
    pub fn keep_login_ends(&self, profile: &str, at: u64) {
        self.0.ends.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(profile.to_owned(), at);
    }
    /// When what the profile's plan has left was read, as its computer
    /// told it, in seconds since 1970: none where it did not say.
    pub fn read_at(&self, profile: &str) -> Option<u64> {
        self.0.read.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).copied()
    }
    /// Whether what the profile's plan has left is being asked now.
    pub fn asking_usage(&self, profile: &str) -> bool {
        self.0.readings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).is_some_and(|reading| reading.1)
    }
    /// Asks this computer which version of each profile's agent it has,
    /// and the newest, as `ask_usage` asks the plans. Asked only of a
    /// computer that told it can say: one of before 0.26 cannot. One asked
    /// already is asked once more when that ends, so that what it tells
    /// was read after this.
    pub fn ask_versions(&self, profiles: &[String], waker: &Waker, fresh: bool) {
        let versions = || self.0.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for profile in profiles {
            {
                let mut versions = versions();
                let version = versions.entry(profile.clone()).or_default();
                if version.asking {
                    version.again = Some(fresh || version.again == Some(true));
                    continue;
                }
                version.asking = true;
            }
            let (route, asked_of, waker) = (self.clone(), profile.clone(), waker.clone());
            let asked = std::thread::Builder::new().name("versions".into()).spawn(move || {
                let mut fresh = fresh;
                loop {
                    let began = Instant::now();
                    let told = route.versions_of(&asked_of, fresh).as_deref().and_then(crate::versions::Told::parse);
                    let mut versions = route.0.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let version = versions.entry(asked_of.clone()).or_default();
                    if told.is_some() {
                        version.told = told;
                    }
                    version.ended = Some(began);
                    let again = version.again.take();
                    version.asking = again.is_some();
                    drop(versions);
                    route.wake(&waker);
                    match again {
                        Some(anew) => fresh = anew,
                        None => break,
                    }
                }
            });
            if asked.is_err() {
                let mut versions = versions();
                let version = versions.entry(profile.clone()).or_default();
                (version.asking, version.again) = (false, None);
            }
        }
    }
    /// The same of those of `profiles` alone whose versions were not read
    /// for `age`, nor are being read: as they are kept there.
    pub fn ask_versions_after(&self, profiles: &[String], age: Duration, waker: &Waker) {
        let due: Vec<String> = {
            let versions = self.0.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let due = |id: &&String| versions.get(*id).is_none_or(|version| !version.asking && version.ended.is_none_or(|began| began.elapsed() >= age));
            profiles.iter().filter(due).cloned().collect()
        };
        self.ask_versions(&due, waker, false);
    }
    /// Keeps what was read over `before`, an earlier way to this computer
    /// that leads nowhere now, until it is read anew.
    pub fn go_on_from(&self, before: &Connection) {
        fn kept<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
            of.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
        }
        let readings: Vec<_> = kept(&before.0.readings).iter().map(|(id, reading)| (id.clone(), reading.0.clone())).collect();
        let versions: Vec<_> = kept(&before.0.versions).iter().map(|(id, version)| (id.clone(), version.told.clone())).collect();
        for (id, told) in readings {
            let mut mine = kept(&self.0.readings);
            let reading = mine.entry(id).or_default();
            reading.0 = reading.0.take().or(told);
        }
        for (id, told) in versions {
            let mut mine = kept(&self.0.versions);
            let version = mine.entry(id).or_default();
            version.told = version.told.take().or(told);
        }
        for (id, who) in kept(&before.0.accounts).clone() {
            kept(&self.0.accounts).entry(id).or_insert(who);
        }
        for (id, at) in kept(&before.0.ends).clone() {
            kept(&self.0.ends).entry(id).or_insert(at);
        }
    }
    /// A profile's version, here as `versions::of` tells it, there on a
    /// stream of its own.
    fn versions_of(&self, profile: &str, fresh: bool) -> Option<String> {
        if !self.remote() {
            return crate::versions::of(profile, fresh).ok();
        }
        let mut stream = self.stream(false).ok()?;
        stream.reads_within(Some(Duration::from_secs(40))).ok()?;
        wire::send(&mut stream, &Request::Versions { profile: profile.to_owned(), fresh }.encode()).ok()?;
        match Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).ok()?)? {
            Reply::Text { text } => Some(text),
            _ => None,
        }
    }
    /// The profile's version, as read last.
    pub fn version(&self, profile: &str) -> Option<crate::versions::Told> {
        self.0.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).and_then(|version| version.told.clone())
    }
    /// Whether an ask of the profile's version that began at `since` or
    /// later has ended, whatever it told.
    pub fn version_read_since(&self, profile: &str, since: Instant) -> bool {
        self.0.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).and_then(|version| version.ended).is_some_and(|began| began >= since)
    }
    /// Keeps what a profile's plan has left and its version as if they
    /// were read: for the card's tests.
    #[cfg(test)]
    pub fn keep(&self, profile: &str, reading: Option<Told>, version: Option<crate::versions::Told>) {
        self.0.readings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(profile.to_owned(), (reading, false, false));
        self.0.read.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(profile);
        self.0.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(profile.to_owned(), Versioned { told: version, ..Versioned::default() });
    }
    /// Keeps when a profile's reading was made, as its computer would tell
    /// it: for the page's tests.
    #[cfg(test)]
    pub fn keep_read(&self, profile: &str, read: u64) {
        self.0.read.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(profile.to_owned(), read);
    }
    /// Whether its version is being asked now.
    pub fn asking_version(&self, profile: &str) -> bool {
        self.0.versions.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(profile).is_some_and(|version| version.asking)
    }
    /// What this computer tells of its profiles, or does to them first, in
    /// the words of `moonship profiles`: its answer, as JSON, or why not.
    /// Blocks until it answers.
    pub fn profiles(&self, words: &[String]) -> Result<String, String> {
        self.profiles_within(words, Duration::from_secs(20))
    }
    /// The same, for words that take longer than reading does: an MCP server
    /// that is tried, an agent that signs in. Waits `most` for its answer.
    pub fn profiles_within(&self, words: &[String], most: Duration) -> Result<String, String> {
        let mut stream = self.stream(false).map_err(|_| self.unreachable())?;
        let lost = |_| "This computer did not answer.".to_owned();
        stream.reads_within(Some(most)).map_err(lost)?;
        wire::send(&mut stream, &Request::Profiles { words: words.to_vec() }.encode()).map_err(lost)?;
        match Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).map_err(lost)?) {
            Some(Reply::Text { text }) => Ok(text),
            Some(Reply::Failed { reason }) => Err(reason),
            _ => Err("This computer did not answer.".into()),
        }
    }
    /// Tells this computer what is to be done about the updates of its
    /// agents (`Request::Updates`): how all of them stand then, as JSON, or
    /// why not. Blocks until it answers.
    pub fn updates(&self, words: &[String]) -> Result<String, String> {
        self.asked(&Request::Updates(words.to_vec()))
    }
    /// Asks how Moonship is set up in the agents of this computer, or says
    /// what the person wants of it (`Request::Setup`): how all of it stands
    /// then, as JSON, or why not. Blocks until it is done there.
    pub fn set_up(&self, words: &[&str]) -> Result<String, String> {
        self.asked(&Request::Setup(words.iter().map(|word| (*word).to_owned()).collect()))
    }
    /// What Terminal `id` of this computer printed, as it is kept.
    pub fn printed(&self, id: u32) -> Result<String, String> {
        self.asked(&Request::Text { id })
    }
    fn asked(&self, request: &Request) -> Result<String, String> {
        let mut stream = self.stream(false).map_err(|_| self.unreachable())?;
        let lost = |_| "This computer did not answer.".to_owned();
        stream.reads_within(Some(Duration::from_secs(20))).map_err(lost)?;
        wire::send(&mut stream, &request.encode()).map_err(lost)?;
        match Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).map_err(lost)?) {
            Some(Reply::Text { text }) => Ok(text),
            Some(Reply::Failed { reason }) => Err(reason),
            _ => Err("This computer did not answer.".into()),
        }
    }
    /// The line to the simulators and emulators of this computer, another
    /// one: what is said over it is `crate::devices::wire`'s. Blocks until it is
    /// there.
    pub fn devices(&self) -> io::Result<UnixStream> {
        self.stream(false).and_then(crate::devices::over)
    }
    /// What there is of them, by a look that begins nothing there.
    pub fn glance(&self) -> Option<crate::devices::glance::Glance> {
        crate::devices::glance::Glance::read(&self.asked(&Request::Devices { look: true }).ok()?)
    }
    /// Asks this computer's bridge about talking (`Request::Voice`),
    /// waiting at most `seconds` for its answer.
    pub fn voice(&self, words: &[String], payload: &[u8], seconds: u64) -> Result<String, String> {
        let mut stream = self.stream(false).map_err(|_| "it cannot be reached".to_owned())?;
        let lost = |_| "it did not answer".to_owned();
        stream.reads_within(Some(Duration::from_secs(seconds.max(5)))).map_err(lost)?;
        wire::send(&mut stream, &Request::Voice { words: words.to_vec(), payload: payload.to_vec() }.encode()).map_err(lost)?;
        match Reply::decode(&wire::receive(&mut stream, wire::MAX_FRAME).map_err(lost)?) {
            Some(Reply::Text { text }) => Ok(text),
            Some(Reply::Failed { reason }) if reason.contains("malformed") || reason.contains("through its bridge") => Err("its Moonship is older than 0.30; update it to hear there".into()),
            Some(Reply::Failed { reason }) => Err(reason),
            _ => Err("it did not answer".into()),
        }
    }
    pub fn available(&self, agent: Agent) -> bool {
        if self.remote() {
            self.0.programs.get().is_some_and(|names| names.iter().any(|n| n == agent.name()))
        } else {
            agent.program().is_some()
        }
    }
}

impl Line {
    /// Hears on `stream` from now on: whether anyone still listens.
    pub fn track(&self, stream: &UnixStream) -> bool {
        let mut lines = self.route.lines();
        let Some(line) = lines.iter_mut().find(|line| line.line == self.number) else { return false };
        line.reader = stream.try_clone().ok();
        !self.route.retired()
    }
    /// The Sidebar was told on its stream, or that broke. The computer
    /// answers for as long as one window hears it.
    pub fn follow(&self, ready: bool) {
        let mut lines = self.route.lines();
        let Some(line) = lines.iter_mut().find(|line| line.line == self.number) else { return };
        line.heard = ready;
        if !ready {
            line.reader = None;
        }
        self.route.heard(lines.iter().any(|line| line.heard), !ready);
    }
    /// The next stream to hear it on, once there is one: none when nobody
    /// listens any more.
    pub fn reconnect(&self) -> Option<UnixStream> {
        self.route.reconnect(|| self.route.lines().iter().any(|line| line.line == self.number))
    }
    /// Its window closes. That is no interruption: what goes on over the way
    /// to the computer does.
    pub fn end(&self) {
        self.route.0.not_yet.told_no_more(self.number);
        let mut lines = self.route.lines();
        let gone: Vec<Hearing> = lines.extract_if(.., |line| line.line == self.number).collect();
        for line in gone {
            if line.heard && !lines.iter().any(|line| line.heard) {
                self.route.heard(false, false);
            }
            if let Some(reader) = line.reader {
                let _ = reader.shutdown(Shutdown::Both);
            }
        }
    }
}

/// What is said of this computer where nothing listens.
fn no_core() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "no Core is running")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    /// Two windows onto one computer have one way to it. One that closes
    /// hears nothing more, and what goes on over that way does not hear of
    /// it.
    #[test]
    fn a_window_that_closes_ends_its_own_line_and_not_the_way_to_the_computer() {
        let route = Connection::new(None, false);
        let (first, second) = (route.line(&Waker::default()), route.line(&Waker::default()));
        let streams = [&first, &second].map(|line| {
            let (ours, theirs) = UnixStream::pair().unwrap();
            assert!(line.track(&ours));
            line.follow(true);
            theirs
        });
        assert!(!route.stale());
        second.end();
        assert_eq!((&streams[1]).read(&mut [0]).unwrap(), 0, "it hears on");
        assert!(second.reconnect().is_none() && !second.track(&streams[1]));
        second.follow(false);
        assert!(!route.stale() && !route.retired());
        assert_eq!(route.interruptions(), 0);
        // The other one's breaks: the computer is away.
        first.follow(false);
        assert!(route.stale());
        assert_eq!(route.interruptions(), 1);
        // One line of two is enough for it to answer.
        let third = route.line(&Waker::default());
        third.follow(true);
        assert!(!route.stale());
        first.follow(false);
        assert!(!route.stale());
    }

    /// What a lost line cut off is asked for once on each line there is
    /// after it, also where the computer is reached by another way then.
    #[test]
    fn what_a_lost_line_cut_off_is_asked_for_once_on_the_next_one() {
        let route = Connection::new(None, false);
        route.follow(true);
        let mut retry = Retry::default();
        retry.asks(&route);
        // It is on its way, or came.
        route.follow(false);
        route.follow(true);
        assert!(!retry.due(&route));
        // The answer ended before the line was known to be lost.
        retry.asks(&route);
        retry.cut();
        assert!(!retry.due(&route), "it is asked for over and over on one line");
        route.follow(false);
        assert!(!retry.due(&route), "it is asked for while the computer is away");
        route.follow(true);
        assert!(retry.due(&route));
        // Asked while there was none, and cut off again on the next.
        route.follow(false);
        retry.asks(&route);
        retry.cut();
        assert!(!retry.due(&route));
        route.follow(true);
        assert!(retry.due(&route));
        retry.asks(&route);
        assert!(!retry.due(&route));
        retry.cut();
        assert!(!retry.due(&route));
        let another = Connection::new(None, false);
        another.follow(true);
        assert!(retry.due(&another));
        another.retire();
        assert!(!retry.due(&another));
    }

    /// Who is signed in there, and until when, is known while a new way has
    /// not told it yet.
    #[test]
    fn a_new_way_to_a_computer_knows_whose_its_accounts_are_until_it_reads_them() {
        let (before, now) = (Connection::new(None, false), Connection::new(None, false));
        for id in ["claude", "claude@work"] {
            before.keep_account(id, "alex@example.com");
            before.keep_login_ends(id, 7);
        }
        now.keep_account("claude", "kim@example.com");
        now.keep_login_ends("claude", 9);
        now.go_on_from(&before);
        assert_eq!((now.account("claude").as_deref(), now.login_ends("claude")), (Some("kim@example.com"), Some(9)));
        assert_eq!((now.account("claude@work").as_deref(), now.login_ends("claude@work")), (Some("alex@example.com"), Some(7)));
    }

    /// What still runs for a line that ended, as its thread on the way to
    /// the computer, does not take the next one for it.
    #[test]
    fn a_line_that_ended_is_not_the_next_one() {
        let route = Connection::new(None, false);
        let (_first, second) = (route.line(&Waker::default()), route.line(&Waker::default()));
        second.end();
        let third = route.line(&Waker::default());
        let (ours, theirs) = UnixStream::pair().unwrap();
        assert!(third.track(&ours));
        assert!(!second.track(&UnixStream::pair().unwrap().0), "it goes on as the next one");
        third.end();
        assert_eq!((&theirs).read(&mut [0]).unwrap(), 0, "it hears on");
    }
}
