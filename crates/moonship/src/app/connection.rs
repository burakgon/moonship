//! A window may have several live Sidebars. Each subscription, reader
//! and writer holds its own immutable destination for its whole lifetime.
//! Switching which one is visible never redirects work already in flight.
use crate::{
    agents::Agent,
    bridge, cli, directory,
    models::{Choice, Model},
    settings::Settings,
    wire::{self, Reply, Request},
};
use desktop::window::Waker;
use std::{
    collections::HashMap,
    io,
    net::Shutdown,
    os::unix::net::UnixStream,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Default)]
pub struct Connection(Arc<Inner>);

#[derive(Default)]
struct Inner {
    host: Option<bridge::Destination>,
    keeper: OnceLock<bridge::Keeper>,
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
    reader: Mutex<Option<UnixStream>>,
}

impl Connection {
    pub fn new(host: Option<bridge::Destination>, single: bool) -> Self {
        let this = Self(Arc::new(Inner {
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
    pub fn host(&self) -> Option<&bridge::Destination> {
        self.0.host.as_ref()
    }
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn name(&self) -> &str {
        self.host().map_or("local", |h| &h.name)
    }
    pub fn remote(&self) -> bool {
        self.host().is_some()
    }
    pub fn stream(&self, start: bool) -> io::Result<UnixStream> {
        if self.0.retired.load(Ordering::Acquire) {
            return Err(io::Error::other("computer removed"));
        }
        if let Some(remote) = self.host() {
            return remote.stream();
        }
        let stream = cli::local_connection(start)?.ok_or_else(|| io::Error::other("no Core is running"))?;
        let keeper = bridge::Keeper::current()?;
        if *self.0.keeper.get_or_init(|| keeper) != keeper {
            self.retire();
            return Err(io::Error::other("local Keeper changed"));
        }
        Ok(stream)
    }
    pub fn outdated(&self) -> bool {
        self.0.retired.load(Ordering::Acquire)
            || self.0.keeper.get().is_some_and(|k| k.check().is_err())
            || self.host().is_some_and(|host| host.state() == "restarted")
    }
    pub fn reconnect(&self, wanted: impl Fn() -> bool) -> Option<UnixStream> {
        let mut delay = Duration::from_millis(50);
        let mut attempts = 0;
        while wanted() && !self.0.retired.load(Ordering::Acquire) {
            if let Ok(stream) = self.stream(false) {
                return Some(stream);
            }
            attempts += 1;
            if !self.remote() && attempts >= 40 {
                self.retire();
                return None;
            }
            std::thread::sleep(delay);
            if self.remote() {
                delay = (2 * delay).min(Duration::from_millis(500));
            }
        }
        None
    }
    pub fn track(&self, stream: &UnixStream) -> bool {
        let mut reader = self.0.reader.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        *reader = stream.try_clone().ok();
        !self.0.retired.load(Ordering::Acquire)
    }
    pub fn retired(&self) -> bool {
        self.0.retired.load(Ordering::Acquire)
    }
    pub fn retire(&self) {
        self.0.retired.store(true, Ordering::Release);
        self.0.ready.store(false, Ordering::Release);
        if let Some(reader) = self.0.reader.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            let _ = reader.shutdown(Shutdown::Both);
        }
    }
    pub fn interruptions(&self) -> u64 {
        self.0.interruptions.load(Ordering::Acquire)
    }
    pub fn follow(&self, ready: bool) {
        if ready {
            self.0.synced.store(true, Ordering::Release);
            self.0.ready.store(true, Ordering::Release);
        } else {
            self.0.ready.store(false, Ordering::Release);
            self.0.interruptions.fetch_add(1, Ordering::AcqRel);
            self.0.reader.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
        }
    }
    pub fn screen_ready(&self, ready: bool) {
        if self.0.single && self.remote() {
            self.follow(ready);
        }
    }
    pub fn stale(&self) -> bool {
        (self.remote() || self.0.synced.load(Ordering::Acquire)) && !self.0.ready.load(Ordering::Acquire)
    }
    pub fn disconnected(&self) -> bool {
        self.stale() && self.0.synced.load(Ordering::Acquire)
    }
    pub fn shell(&self, settings: &Settings) -> (Vec<String>, String, Vec<String>) {
        if self.remote() { Default::default() } else { cli::local_shell(settings) }
    }
    fn agent_names(&self) -> Option<Vec<String>> {
        let mut stream = self.stream(false).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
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
                waker.wake();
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
        stream.set_read_timeout(Some(Duration::from_secs(20))).ok()?;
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
        Choice { model: model.id, effort }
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
            Some(level) => Choice { model: format!("{}-{level}", model.id), effort: level },
            None => Choice { model: model.id, effort: String::new() },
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
