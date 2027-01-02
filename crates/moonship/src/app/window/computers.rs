//! A computer has its own subscription, writer and navigation history.
//! Only the visible one attaches to screens. Looking at a Sidebar must
//! never dial a saved SSH address or create a new Terminal.
use super::*;
use crate::app::computers::{self, Choice, Computers, Link, Machine, Next, Trouble};
use crate::app::connection::Line;
use crate::app::question::{Question, Tone, Words};
use crate::app::sidebar::{kept::Kept, parts::TabPlace, task_lines::TaskLine, Action, Group, Holds};
use crate::app::windows::Reach;
use crate::bridge::{self, Computer, Step};
use crate::network::picture;
use crate::notifications::Read;
use std::collections::HashSet;
use std::sync::Mutex;

mod setting_up;
mod updates;

/// How long the window waits for a computer it is to go to.
const VISIT: Duration = Duration::from_secs(20);
/// How long the way to a computer is broken before that is worth a word.
const BROKEN: Duration = Duration::from_secs(2);

/// A computer by its name, with the way to it and its list where it told that
/// since the window opened, and how one gets to it now.
pub(super) type Reached<'a> = (&'a str, Option<(&'a Connection, &'a Bar)>, crate::app::new_work::world::Link);

#[derive(Default)]
pub(super) struct Fleet {
    hosts: Vec<Computer>,
    /// Whether the list of them was read yet.
    read: bool,
    /// The App ended twice as it opened: no other computer is looked for, until
    /// a person does (ADR-0097).
    rests: bool,
    /// Other computers' Moonship, working on this one over SSH.
    incoming: Vec<Computer>,
    others: HashMap<String, Parked>,
    /// What each of them told last of its projects, for the list of the main
    /// window: read with its first look at them.
    kept: Option<Kept>,
    /// What is left of the list of a computer whose Keeper ended, for the
    /// next one there: the pages of the browser are the window's own.
    left: HashMap<String, Vec<sidebar::parts::Part>>,
    due: Option<Instant>,
    scan: Option<mpsc::Receiver<Option<Scan>>>,
    jobs: HashMap<String, Job>,
    errors: HashMap<String, Trouble>,
    /// Why the Moonship on a computer could not be updated.
    refused: HashMap<String, String>,
    /// Those that are brought up to date, and what is told of it.
    updates: updates::Updates,
    /// Those whose agents are set up, and what is told of that.
    set_ups: setting_up::SetUps,
    /// Those the user stopped while they connected: how that ends is no
    /// failure.
    stopped: HashSet<String>,
    /// How the jobs ended since the window last looked.
    done: Vec<(String, Doing, Result<(), Trouble>)>,
    /// What was asked for a computer while a job went on, done after it.
    then: HashMap<String, Doing>,
    /// The windows of their own in which a person had one connected again.
    asked: HashMap<String, View>,
    after: Option<Visit>,
    /// The Keeper of this computer that was asked last for the tabs that wait.
    asked_for_tabs: Arc<Mutex<Option<bridge::Keeper>>>,
    /// The way to the computer in front that leads nowhere any more, as
    /// another Keeper runs there since.
    left_behind: Option<Connection>,
    /// The next way to the computer of a window of its own, while its first
    /// stream is opened.
    next: Option<(Line, mpsc::Receiver<UnixStream>)>,
    /// Where that stood which was in front of a computer that is not itself
    /// in front, until there is a way to the next Keeper there.
    fronts: HashMap<String, TabPlace>,
}

/// What is done to a saved computer, beside the window: SSH and the
/// Bridge's worker can take seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Doing {
    Connect,
    Disconnect,
    /// Moonship is put there or updated, then it is connected.
    Install,
    /// Saved with this route, then connected; left out again if it could
    /// not be.
    Add(String, Next),
    /// Another route, and what follows.
    Set(String, Next),
    Remove,
}

impl Doing {
    /// Whether it ends in a connection, and can be stopped on the way.
    fn connects(&self) -> bool {
        match self {
            Doing::Connect | Doing::Install | Doing::Add(..) => true,
            Doing::Set(_, then) => *then != Next::Nothing,
            Doing::Disconnect | Doing::Remove => false,
        }
    }
}

struct Job {
    doing: Doing,
    /// It is connected already, and stays so where this is stopped.
    keeps: bool,
    /// How far the putting there has come.
    step: Arc<Mutex<Option<Step>>>,
    /// Asked to stop, and ended: a stop goes on until the job is over, as
    /// a worker can start after the first try to stop it. Once it is, what
    /// is asked next is not stopped with it.
    stop: Arc<AtomicBool>,
    over: Arc<Mutex<bool>>,
    answer: mpsc::Receiver<Result<(), Trouble>>,
}

/// What to do on a computer once it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Then {
    Show,
    /// The page of new work in the project of a folder there.
    StartIn(String),
    /// A workspace there where it was left, or its page where none of its
    /// tabs is open; and its page whatever of it is open.
    Resume(String),
    Work(String),
    Folder,
    /// Without a project, in one of its folders: with none said where that
    /// was written last.
    Loose(Option<String>),
    /// The question whether a workspace there is deleted.
    Delete(String),
    /// The page of a pull request there, with its Review card open where the
    /// second says so.
    Pull(Box<crate::app::pulls_page::Row>, bool),
    /// A Terminal that was just opened there, and what it is called until its
    /// computer lists it.
    Opened { label: String, id: u32 },
    /// GitHub's own sign-in, in the folder of a project there.
    SignIn(String),
    /// The page of a folder of this computer that came from outside.
    Given(String),
    /// A Terminal pressed while the way to its computer was being renewed, by
    /// the number that the Keeper named here gave it; where another runs
    /// there since, the workspace it was in. Shown `as_left`, what was over
    /// it comes with it, as at a press on the row of its workspace.
    Terminal { id: u32, keeper: String, workspace: Option<String>, as_left: bool },
    /// What a notification tells of that was pressed then.
    Told { notice: Box<Read>, keeper: String },
}

impl Then {
    /// Whether it leads to one of the projects: that is known once the
    /// computer has told them.
    fn asks_projects(&self) -> bool {
        matches!(self, Then::StartIn(_) | Then::Resume(_) | Then::Work(_) | Then::Delete(_) | Then::Pull(..) | Then::Terminal { workspace: Some(_), .. } | Then::Told { .. })
    }

    /// Whether it waits for a computer that was connected as it was asked.
    fn kept(&self) -> bool {
        matches!(self, Then::Terminal { .. } | Then::Told { .. })
    }
}

/// What a person waits for on a computer, until it answers.
#[derive(Clone)]
struct Visit {
    name: String,
    then: Then,
    /// Whether it waits for a way that comes back by itself, and begins none
    /// to a computer that the person let go of.
    kept: bool,
    until: Instant,
    /// Whether the way there is seen to, where it needs that. The list of
    /// computers is up to a second old: a way that broke since stands in it
    /// as before, and its next look says what a press right then was for.
    begun: bool,
    /// The window of its own in which it was asked for: what is open in the
    /// main one is then no sign that the person went elsewhere.
    from: Option<View>,
}

struct Parked {
    connection: Connection,
    bar: Bar,
    requests: mpsc::Sender<Ask>,
    alerts: Alerts,
    trail: Trail<Spot>,
    told: bool,
}

impl Parked {
    /// `holds` is what a window of its own is for.
    fn open(view: View, line: Line, writer: UnixStream, holds: Option<Holds>) -> Self {
        let (requests, queue) = mpsc::channel();
        let told = sidebar::Shared::default();
        let mut bar = Bar::new(told.clone());
        if let Some(holds) = holds {
            bar = bar.holding(holds);
        }
        let connection = line.route.clone();
        bar.away = connection.remote();
        std::thread::spawn(move || sidebar::follow(&told, &line));
        let route = connection.clone();
        let replies = view.waker();
        std::thread::spawn(move || write_to(&route, Some(writer), &queue, || replies.wake()));
        Self {
            connection,
            bar,
            requests,
            alerts: Alerts::default(),
            trail: Trail::default(),
            told: false,
        }
    }

    fn ready(&self) -> bool {
        self.told && !self.connection.stale()
    }

    /// Whether it answered before and does not for the moment.
    fn lost(&self) -> bool {
        self.told && lost(&self.connection)
    }

    /// Takes what its Core told. Whether that is of its tabs, where there is
    /// something new.
    fn take_told(&mut self, view: View) -> Option<bool> {
        let changed = self.bar.take().is_some();
        self.told |= changed;
        let listed = self.told && self.bar.sync_projects(&self.connection, view);
        (changed || listed).then_some(changed)
    }
}

/// Whether the way to a computer that was heard is broken, and the Keeper it
/// leads to runs on as far as is known.
fn lost(route: &Connection) -> bool {
    route.stale() && !route.ended() && !route.retired()
}

// File systems, process checks and Unix listeners can stall. A slow
// profile must never hold up the event thread, even on a different host.
struct Scan {
    hosts: Vec<Computer>,
    incoming: Vec<Computer>,
    opened: Vec<(Connection, UnixStream)>,
    /// The ways that lead nowhere now, and whether that is so for good, as
    /// another Keeper runs there.
    obsolete: Vec<(Connection, bool)>,
}
impl Scan {
    fn read(known: HashMap<String, Connection>, active: String, requested: Option<String>) -> Option<Self> {
        // A window test holds the list back, as a slow disk does.
        #[cfg(debug_assertions)]
        if let Some(gate) = std::env::var_os("MOONSHIP_TEST_COMPUTERS_GATE").map(std::path::PathBuf::from) {
            while gate.exists() {
                let _ = std::fs::write(gate.with_extension("waits"), []);
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let (incoming, hosts): (Vec<Computer>, Vec<Computer>) = bridge::tended().ok()?.into_iter().partition(|h| h.name.starts_with('@'));
        let mut obsolete = Vec::new();
        for (name, c) in &known {
            let outdated = c.outdated();
            if outdated || (c.remote() && !hosts.iter().any(|h| h.name == *name && h.state != "offline")) {
                obsolete.push((c.clone(), outdated));
            }
        }
        let mut opened = Vec::new();
        for name in std::iter::once("local").chain(hosts.iter().filter(|h| h.state == "online").map(|h| h.name.as_str())) {
            if name == active && requested.as_deref() != Some(name) {
                continue;
            }
            if let Some(route) = known.get(name)
                && !obsolete.iter().any(|(old, _)| old.same(route))
            {
                continue;
            }
            let host = if name == "local" {
                None
            } else {
                let Ok(Some(host)) = bridge::online(name) else {
                    continue;
                };
                Some(host)
            };
            let c = Connection::new(host, false);
            if let Ok(writer) = c.stream(false) {
                opened.push((c, writer));
            }
        }
        Some(Self { hosts, incoming, opened, obsolete })
    }
}

impl Fleet {
    pub(super) fn new(rests: bool) -> Fleet {
        Fleet { rests, ..Fleet::default() }
    }

    pub(super) fn connecting_to(&self) -> Option<&str> {
        self.after.as_ref().map(|visit| visit.name.as_str())
    }

    pub(super) fn cancel_visit(&mut self) {
        self.after = None;
    }

    /// The window goes over to a computer no more where that was its own
    /// doing. What somebody asked for there waits on.
    pub(super) fn take_back_visit(&mut self, name: &str) {
        self.after.take_if(|visit| visit.name == name && visit.then == Then::Show);
    }

    /// The ways to the computers that are not in front and answer.
    pub(super) fn answering(&self) -> impl Iterator<Item = &Connection> {
        self.others.values().filter(|parked| parked.ready()).map(|parked| &parked.connection)
    }

    /// Which Moonship the way to a computer ends at, as was seen last.
    pub(super) fn ends_at(&self, name: &str) -> Option<crate::update::Version> {
        self.hosts.iter().find(|host| host.name == name)?.version
    }

    /// The way to this computer, where another is in front.
    pub(super) fn local(&self) -> Option<&Connection> {
        self.others.get("local").map(|parked| &parked.connection)
    }

    /// The Keeper of this computer that was asked last for the tabs that wait.
    /// One that a phone or a command begins has none of them until it is.
    pub(super) fn asked_for_tabs(&self) -> Option<bridge::Keeper> {
        *self.asked_for_tabs.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether a computer that is not in front answers.
    pub(super) fn reaches(&self, name: &str) -> bool {
        self.ready(name)
    }

    /// Goes over to a computer as soon as it answers, unless that is so.
    pub(super) fn visit(&mut self, view: View, name: &str, then: Then) {
        if self.after.is_none() && !self.jobs.contains_key(name) {
            let kept = then.kept();
            self.awaits(view, Visit { name: name.to_owned(), then, kept, until: Instant::now() + VISIT, begun: true, from: None });
        }
    }

    /// They are looked for from now on. Whether they were not.
    fn looks(&mut self) -> bool {
        self.due = self.due.filter(|_| !self.rests);
        std::mem::take(&mut self.rests)
    }

    fn awaits(&mut self, view: View, visit: Visit) {
        self.looks();
        self.due = None;
        self.after = Some(visit);
        view.waker().wake_after(VISIT + Duration::from_millis(1));
    }

    /// Sees to the way to a computer that somebody waits for, where the list
    /// says that there is none now. Whether it said so.
    fn sees_to(&mut self, view: View, name: &str, kept: bool) -> bool {
        let away = self.away(name);
        if kept {
            // What is kept for it waits as long as it takes to come back.
            if away {
                let name = name.to_owned();
                std::thread::spawn(move || bridge::hurry(&name));
            }
            return away;
        }
        let none = away || name == "local" || self.connected(name) == Some(false);
        if none {
            self.run(view, name.to_owned(), Doing::Connect);
        }
        none
    }

    /// The list of a computer that is not in front, by its name.
    pub(super) fn bar_named(&mut self, name: &str) -> Option<&mut Bar> {
        self.others.get_mut(name).map(|parked| &mut parked.bar)
    }

    pub(super) fn bar_mut(&mut self, route: &Connection) -> Option<&mut Bar> {
        self.others.get_mut(route.name()).filter(|p| p.connection.same(route)).map(|p| &mut p.bar)
    }

    /// Puts what a list had whose Terminals are gone in the next one of the
    /// same computer, or keeps it until that is there.
    pub(super) fn join_next(&mut self, name: &str, part: sidebar::parts::Part) {
        let part = part.without_terminals();
        if part.is_empty() {
            return;
        }
        match self.others.get_mut(name) {
            Some(next) => {
                next.bar.join(part);
            }
            None => self.left.entry(name.to_owned()).or_default().push(part),
        }
    }

    /// The lists of the other computers, each by the name of that.
    pub(super) fn bars_mut(&mut self) -> impl Iterator<Item = (&str, &mut Bar)> {
        self.others.iter_mut().map(|(name, parked)| (name.as_str(), &mut parked.bar))
    }

    /// The browser told that a page is gone, which no list has: one of a
    /// computer that has none now.
    pub(super) fn page_gone(&mut self, number: u32) {
        self.left.values_mut().flatten().for_each(|part| part.page_gone(number));
    }

    /// Nothing is kept any more for the next list of a computer: the pages of
    /// the browser that were.
    pub(super) fn leave_behind(&mut self, name: &str) -> Vec<u32> {
        self.left.remove(name).into_iter().flatten().flat_map(|part| part.pages()).collect()
    }

    /// Where one has been on another computer, by the way to it.
    pub(super) fn trail_mut(&mut self, route: &Connection) -> Option<&mut Trail<Spot>> {
        self.others.get_mut(route.name()).filter(|p| p.connection.same(route)).map(|p| &mut p.trail)
    }

    /// The way to ask something of another computer, over this connection.
    pub(super) fn requests(&self, route: &Connection) -> Option<mpsc::Sender<Ask>> {
        self.others.get(route.name()).filter(|p| p.connection.same(route)).map(|p| p.requests.clone())
    }

    /// Tells each other computer's list which windows have what is there.
    pub(super) fn tell_windows(&mut self, view: View) {
        for (name, parked) in &mut self.others {
            parked.bar.tell_windows(windows::held(view, name));
        }
    }

    /// Every computer of the window, this one first, then those that are
    /// saved: the way to it with its list, where it told that since the window
    /// opened, and how one gets to it now. `front` is the one in front, with
    /// its list.
    pub(super) fn reached<'a>(&'a self, front: &'a Connection, bar: &'a Bar) -> Vec<Reached<'a>> {
        use crate::app::new_work::world::Link;
        let saved = self.hosts.iter().map(|host| host.name.as_str());
        let names = std::iter::once("local").chain(saved).chain(Some(front.name()).filter(|name| *name != "local" && !self.hosts.iter().any(|host| host.name == *name)));
        let of = |name: &'a str| {
            let way = if name == front.name() { Some((front, bar)) } else { self.others.get(name).map(|parked| (&parked.connection, &parked.bar)) };
            let there = way.is_some_and(|(route, bar)| bar.projects.ready && !route.stale_for(BROKEN) && !route.retired());
            let state = self.hosts.iter().find(|host| host.name == name).map_or("online", |host| host.state.as_str());
            let link = match state {
                _ if self.jobs.get(name).is_some_and(|job| job.doing.connects()) => Link::Connecting,
                "online" if there => Link::There,
                // Lost for a moment, or its list has yet to come.
                "online" | "connecting" if way.is_none_or(|(route, bar)| !route.disconnected() || !bar.projects.ready) && (name != "local" || way.is_some()) => Link::Connecting,
                _ => Link::Off,
            };
            (name, way.filter(|(_, bar)| bar.projects.ready), link)
        };
        names.map(of).collect()
    }

    /// The projects of a computer as it told them last, before this window
    /// or before the person disconnected it.
    pub(super) fn told_last(&self, name: &str) -> Option<&Bar> {
        self.kept.as_ref()?.list(name)
    }

    pub(super) fn routes(&self) -> Vec<Connection> {
        self.others.values().map(|parked| parked.connection.clone()).collect()
    }

    /// Every other computer the list has, in its order, with the way to
    /// it, its list as last told, and whether it answers now (0.31).
    pub(super) fn every_bar(&self) -> impl Iterator<Item = (&str, &Connection, &Bar, bool)> {
        std::iter::once("local")
            .chain(self.hosts.iter().map(|host| host.name.as_str()))
            .filter_map(|name| self.others.get(name).filter(|parked| parked.told).map(|parked| (name, &parked.connection, &parked.bar, parked.ready())))
    }

    /// The other computers that answer, in the order of the list.
    pub(super) fn ready_bars(&self) -> impl Iterator<Item = (&str, &Bar)> {
        std::iter::once("local")
            .chain(self.hosts.iter().map(|host| host.name.as_str()))
            .filter_map(|name| self.others.get(name).filter(|parked| parked.ready()).map(|parked| (name, &parked.bar)))
    }

    /// Besides the computer in front, the saved ones that do not answer now,
    /// by name; and whether one that does has its projects still to tell,
    /// as each has right after it is connected.
    pub(super) fn unlisted(&self, active: &Connection) -> (Vec<String>, bool) {
        let mut telling = self.others.get("local").is_some_and(|parked| !parked.told || parked.bar.projects.untold());
        let mut away = Vec::new();
        for host in self.hosts.iter().filter(|host| host.name != active.name()) {
            match self.others.get(&host.name).filter(|parked| parked.ready()) {
                Some(parked) => telling |= parked.bar.projects.untold(),
                None if host.state == "online" => telling = true,
                None => away.push(crate::app::text_field::visible(&host.name)),
            }
        }
        (away, telling)
    }

    pub(super) fn bar(&self, route: &Connection) -> Option<&Bar> {
        self.others.get(route.name()).filter(|p| p.connection.same(route)).map(|p| &p.bar)
    }

    pub(super) fn waiting(&self) -> usize {
        self.others.iter().filter(|(name, p)| self.listed(name, p)).map(|(_, p)| p.bar.waiting()).sum()
    }

    fn ready(&self, name: &str) -> bool {
        self.others.get(name).is_some_and(Parked::ready)
    }

    /// Whether a saved computer is one to connect to, or to disconnect.
    pub(super) fn connected(&self, name: &str) -> Option<bool> {
        self.hosts.iter().find(|host| host.name == name).map(|host| host.state != "offline")
    }

    /// Whether it is wanted and away: Moonship tries again by itself.
    pub(super) fn away(&self, name: &str) -> bool {
        self.hosts.iter().any(|host| host.name == name && host.state == "retrying")
    }

    /// Whether it is just being added to the list.
    fn adding(&self, name: &str) -> bool {
        self.jobs.get(name).is_some_and(|job| matches!(job.doing, Doing::Add(..)))
    }

    /// Whether a way to a computer that breaks is renewed by itself: it is
    /// connected, and nobody has that ended just now.
    fn renews(&self, name: &str) -> bool {
        let ends = self.jobs.get(name).is_some_and(|job| matches!(job.doing, Doing::Disconnect | Doing::Remove));
        !ends && (name == "local" || self.connected(name) == Some(true))
    }

    /// Whether what is lost of the computer in front, or of the one of a
    /// window, waits for a person: else it goes on by itself.
    pub(super) fn waits(&self, route: &Connection) -> bool {
        self.connected(route.name()) == Some(false) || self.left_behind.as_ref().is_some_and(|left| left.same(route))
    }

    /// The ways the windows go by, `front` being that to the computer in
    /// front, and which of the saved ones are connected. `back` where this
    /// computer's tabs are there, and not on their way back.
    fn reach(&self, front: &Connection, ended: Option<(&'static str, bool)>, back: bool) -> Reach {
        let others = self.others.values().filter(|parked| parked.ready() && (back || parked.connection.remote()));
        let left = self.left_behind.as_ref().filter(|left| left.same(front)).map(Connection::name);
        Reach {
            ways: std::iter::once(front).chain(others.map(|parked| &parked.connection)).cloned().collect(),
            saved: self.hosts.iter().map(|host| (host.name.clone(), host.state != "offline" && left != Some(&host.name))).collect(),
            ended,
        }
    }

    /// Opens the next way to the computer of a window of its own: beside the
    /// window, as a computer can take its time.
    fn go_over(&mut self, view: View, line: Line) {
        self.others.clear();
        let (opened, stream) = mpsc::channel();
        self.next = Some((line.clone(), stream));
        let waker = view.own_waker();
        std::thread::spawn(move || {
            if let Some(stream) = line.reconnect() {
                let _ = opened.send(stream);
                waker.wake();
            }
        });
    }

    /// Whether a window of its own that `holds` this can go over by `way`,
    /// as its computer told all there is.
    fn there(&mut self, view: View, way: &Connection, holds: &Holds) -> bool {
        if let Some((line, stream)) = self.next.take_if(|(line, _)| line.route.same(way)) {
            match stream.try_recv() {
                Ok(stream) => {
                    self.others.insert(way.name().to_owned(), Parked::open(view, line, stream, Some(holds.clone())));
                }
                Err(_) => self.next = Some((line, stream)),
            }
        }
        let Some(parked) = self.others.get_mut(way.name()).filter(|parked| parked.connection.same(way)) else { return false };
        parked.take_told(view);
        parked.ready() && !parked.bar.projects.untold()
    }

    pub(super) fn run(&mut self, view: View, name: String, doing: Doing) {
        self.looks();
        if matches!(doing, Doing::Disconnect | Doing::Remove) {
            // Whoever lets go of a computer waits for it no more.
            self.after.take_if(|visit| visit.name == name);
        }
        if let Some(job) = self.jobs.get(&name) {
            // A computer connecting is stopped for what is asked now, which
            // comes once that is over; to disconnect it, stopping is enough,
            // but where it was connected before.
            let (connecting, keeps) = (job.doing.connects(), job.keeps);
            if connecting && doing != Doing::Connect {
                self.stop(view, name.clone());
            }
            if doing != Doing::Disconnect || !connecting || keeps {
                self.then.insert(name, doing);
            }
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (stop, over) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(false)));
        let step = Arc::new(Mutex::new(None));
        self.errors.remove(&name);
        self.refused.remove(&name);
        self.stopped.remove(&name);
        let keeps = doing == Doing::Install && self.hosts.iter().any(|host| host.name == name && host.state == "online");
        if doing == Doing::Install && self.older(&name).is_some() {
            self.updates.began(&name);
        }
        self.jobs.insert(name.clone(), Job { doing: doing.clone(), keeps, step: step.clone(), stop: stop.clone(), over: over.clone(), answer: rx });
        self.due = None;
        let address = match &doing {
            Doing::Add(route, _) | Doing::Set(route, _) => route.clone(),
            _ => self.hosts.iter().find(|host| host.name == name).map_or_else(|| name.clone(), |host| host.address.clone()),
        };
        let (waker, asked_for_tabs) = (view.waker(), self.asked_for_tabs.clone());
        std::thread::spawn(move || {
            let trouble = |reason: String| Trouble::read(&reason, &address);
            let change = |what: &str, route: &str| bridge::change(what, &name, route).map_err(trouble);
            let follow = |then: Next| match then {
                Next::Nothing => Ok(()),
                Next::Connect => change("connect", ""),
                Next::Install => {
                    let told = |now: Step| {
                        let before = step.lock().unwrap_or_else(|e| e.into_inner()).replace(now);
                        if before != Some(now) {
                            waker.wake();
                        }
                    };
                    bridge::install(&name, &stop, told).map_err(|failure| match failure {
                        bridge::Failure::Place(says) => Trouble::said(says),
                        bridge::Failure::Connect(reason) => Trouble::said(format!("Moonship is on {name} now and connects to it again by itself. {}", trouble(reason).while_retrying())),
                    })
                }
            };
            let result = match doing {
                // Its tabs come back as when the App opens on it. Where they
                // do not yet, all else is there, and they are asked for again
                // beside it.
                Doing::Connect if name == "local" => match cli::bring_back() {
                    Ok((tabs, keeper)) => {
                        *asked_for_tabs.lock().unwrap_or_else(|e| e.into_inner()) = keeper;
                        if let cli::Tabs::Refused(why) = tabs {
                            Connection::asks_again_for_tabs(why);
                        }
                        Ok(())
                    }
                    Err(e) => {
                        Connection::does_not_begin(&e);
                        Err(Trouble::said(crate::store::words(&e)))
                    }
                },
                Doing::Connect => follow(Next::Connect),
                Doing::Install => follow(Next::Install),
                Doing::Disconnect => change("disconnect", ""),
                // One that was never saved, as an add stopped for it, is gone.
                Doing::Remove => match bridge::change("remove", &name, "") {
                    Err(reason) if !reason.contains("missing or invalid bridge") => Err(trouble(reason)),
                    _ => Ok(()),
                },
                Doing::Set(route, then) => change("set", &route).and_then(|()| follow(then)),
                Doing::Add(route, then) => match bridge::change("add", &name, &route) {
                    // Saved before it failed: another try connects it.
                    Err(reason) if reason.contains("already exists") => Err(Trouble::said(format!("There is a computer called {name} already. Give this one another name."))),
                    Err(reason) => Err(trouble(reason)),
                    Ok(()) => {
                        let connected = if stop.load(Ordering::SeqCst) { Err(Trouble::said("stopped".into())) } else { follow(then) };
                        // Never online, it leaves the list again.
                        if connected.is_err() {
                            let _ = bridge::change("remove", &name, "");
                        }
                        connected
                    }
                },
            };
            {
                let mut over = over.lock().unwrap_or_else(|e| e.into_inner());
                if stop.load(Ordering::SeqCst) && !keeps {
                    let _ = bridge::change("disconnect", &name, "");
                }
                *over = true;
            }
            let _ = tx.send(result);
            waker.wake();
        });
    }

    /// Stops a computer connecting. The job that connects it ends by
    /// itself once its worker is gone.
    pub(super) fn stop(&mut self, view: View, name: String) {
        // One that something else connects is disconnected like any other.
        let Some(job) = self.jobs.get(&name) else { return self.run(view, name, Doing::Disconnect) };
        job.stop.store(true, Ordering::SeqCst);
        let (over, keeps) = (job.over.clone(), job.keeps);
        self.stopped.insert(name.clone());
        if keeps {
            return;
        }
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(20);
            while Instant::now() < until {
                {
                    let over = over.lock().unwrap_or_else(|e| e.into_inner());
                    if *over {
                        break;
                    }
                    let _ = bridge::change("disconnect", &name, "");
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }

    /// Each saved computer as the card shows it, in the order of the list,
    /// then one still being added, then those working on this one.
    pub(super) fn machines(&self, active: &Connection) -> Vec<Machine> {
        let mut machines: Vec<_> = self
            .hosts
            .iter()
            .map(|h| {
                let job = self.jobs.get(&h.name);
                let link = match (job.map(|job| &job.doing), h.state.as_str()) {
                    (Some(Doing::Set(_, Next::Nothing)), _) => Link::Busy("Saving…"),
                    (Some(Doing::Disconnect), _) => Link::Busy("Disconnecting…"),
                    (Some(Doing::Remove), _) => Link::Busy("Removing…"),
                    (Some(_), _) => job.map_or(Link::Connecting, Job::link),
                    // A Sidebar lost for a moment while its Bridge is online
                    // is heard again before it is worth a word.
                    (None, "online") if h.name == active.name() && active.stale_for(BROKEN) => Link::Retrying(None),
                    (None, "online") => Link::Online,
                    (None, "connecting") => Link::Connecting,
                    (None, "retrying") => Link::Retrying((!h.detail.is_empty()).then(|| Trouble::read(&h.detail, &h.address))),
                    // After a restart, why it failed is still known.
                    (None, _) => match self.errors.get(&h.name) {
                        Some(why) => Link::Failed(why.clone()),
                        None if h.detail.is_empty() => Link::Offline,
                        None => Link::Failed(Trouble::read(&h.detail, &h.address)),
                    },
                };
                Machine { name: h.name.clone(), address: address(h), route: h.route.clone(), link, older: h.older(), refused: h.older().and_then(|_| self.refused.get(&h.name).cloned()) }
            })
            .collect();
        for (name, job) in &self.jobs {
            if let Doing::Add(route, _) = &job.doing
                && !self.hosts.iter().any(|h| &h.name == name)
            {
                let address = route.split_whitespace().next().unwrap_or_default().to_owned();
                machines.push(Machine { name: name.clone(), address, route: route.clone(), link: job.link(), older: None, refused: None });
            }
        }
        let now = crate::network::records::now();
        let comes = |h: &Computer| match h.detail.parse() {
            _ if h.state != bridge::KNOWN => Link::Incoming,
            Ok(seen) => Link::Known(Some(picture::last_here(seen, now, crate::sys::utc_offset(now)))),
            Err(_) => Link::Known(None),
        };
        machines.extend(self.incoming.iter().map(|h| Machine { name: h.name.clone(), address: h.address.clone(), route: String::new(), link: comes(h), older: None, refused: None }));
        machines
    }

    /// The Moonship of a computer, where it is before this one.
    pub(super) fn older(&self, name: &str) -> Option<crate::update::Version> {
        self.hosts.iter().find(|host| host.name == name).and_then(Computer::older)
    }

    fn poll(
        &mut self,
        view: View,
        active: &Connection,
    ) -> bool {
        let mut ended = Vec::new();
        self.jobs.retain(|name, job| {
            let result = match job.answer.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => Err(Trouble::said("Connection stopped".into())),
            };
            // It has this one by then, whether or not it answers yet.
            let placed = matches!(*job.step.lock().unwrap_or_else(|e| e.into_inner()), Some(Step::Connecting));
            ended.push((name.clone(), job.doing.clone(), result, placed));
            false
        });
        for (name, doing, result, placed) in ended {
            self.due = None;
            let stopped = self.stopped.remove(&name);
            if doing == Doing::Install {
                self.updates.ended(&name, if result.is_ok() { Some(true) } else { (!stopped && !placed).then_some(false) });
                // Until the next look at it, which tells the very one.
                if result.is_ok() && let Some(host) = self.hosts.iter_mut().find(|host| host.name == name && host.older().is_some()) {
                    host.version = Some(crate::update::Version::current());
                }
            }
            // What the user stopped did not fail.
            let result = if stopped { Ok(()) } else { result };
            if let Err(reason) = &result {
                if self.connecting_to() == Some(&name) {
                    self.after = None;
                }
                if matches!(doing, Doing::Connect | Doing::Install | Doing::Set(..)) {
                    self.errors.insert(name.clone(), reason.clone());
                }
                if doing == Doing::Install {
                    self.refused.insert(name.clone(), reason.says.clone());
                }
            }
            self.done.push((name.clone(), doing, result));
            if let Some(next) = self.then.remove(&name) {
                self.run(view, name, next);
            }
        }
        let mut dirty = false;
        if let Some(job) = &self.scan {
            match job.try_recv() {
                Ok(Some(scan)) => {
                    self.scan = None;
                    self.read = true;
                    self.hosts = scan.hosts;
                    self.incoming = scan.incoming;
                    // One connected since is no longer failed.
                    self.errors.retain(|name, _| self.hosts.iter().any(|h| &h.name == name && h.state == "offline"));
                    self.left_behind = None;
                    for (old, outdated) in scan.obsolete {
                        crate::app::forwards::with(|open| open.stop_route(&old));
                        let name = old.name();
                        if outdated && old.same(active) {
                            self.left_behind = Some(active.clone());
                        }
                        // What a window of its own shows goes on by itself
                        // once that computer is there again, as what is in
                        // front here does.
                        let waits = !outdated && windows::shown(name);
                        if !waits && self.others.get(name).is_some_and(|p| p.connection.same(&old)) {
                            let mut gone = self.others.remove(name).unwrap();
                            // Another Keeper numbers its Terminals anew.
                            if let Some(place) = gone.bar.front_place().filter(|_| outdated) {
                                self.fronts.insert(name.to_owned(), place);
                            }
                            self.join_next(name, gone.bar.part(&sidebar::parts::Goes::default().with_all()));
                            old.retire();
                        }
                    }
                    for (route, writer) in scan.opened {
                        let name = route.name().to_owned();
                        if name == active.name() && self.connecting_to() != Some(&name) {
                            continue;
                        }
                        if !self.others.contains_key(&name) {
                            self.errors.remove(&name);
                            let mut next = Parked::open(view, route.line(&view.own_waker()), writer, None);
                            for left in self.left.remove(&name).into_iter().flatten() {
                                next.bar.join(left);
                            }
                            if let Some(place) = self.fronts.remove(&name) {
                                next.bar.bring_front(place);
                            }
                            self.others.insert(name, next);
                        }
                    }
                    dirty = true;
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => self.scan = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.scan.is_none() && !self.rests && self.due.is_none_or(|at| Instant::now() >= at) {
            let interval = Duration::from_secs(1);
            self.due = Some(Instant::now() + interval);
            view.waker().wake_after(interval + Duration::from_millis(2));
            let (tx, rx) = mpsc::channel();
            self.scan = Some(rx);
            let mut known = HashMap::from([(active.name().to_owned(), active.clone())]);
            known.extend(self.others.iter().map(|(name, p)| (name.clone(), p.connection.clone())));
            let active = active.name().to_owned();
            let requested = self.connecting_to().map(str::to_owned);
            let waker = view.waker();
            std::thread::spawn(move || {
                let _ = tx.send(Scan::read(known, active, requested));
                waker.wake();
            });
        }
        for computer in self.others.values_mut() {
            let changed = computer.take_told(view);
            dirty |= changed.is_some();
            if changed == Some(true) {
                let bar = &computer.bar;
                let seen = windows::seen(computer.connection.name());
                if computer.alerts.hear(&bar.ids(), bar.heard(), |id| seen.contains(&id), Instant::now()) {
                    view.waker().wake_after(alerts::MERGE);
                }
            }
        }
        dirty
    }

    /// Whether what goes on on a computer that is not in front counts here.
    /// For a moment after its way broke it does: most ways are renewed by
    /// then.
    fn listed(&self, name: &str, parked: &Parked) -> bool {
        parked.ready() || parked.lost() && !parked.connection.stale_for(VISIT) && self.renews(name)
    }

    /// Every computer with what is in the list of it, this one first. The one
    /// in front fills in its own rows. One that does not answer has what it
    /// told last, for as long as the person has not let go of it.
    pub(super) fn groups(&self, active: &Connection) -> Vec<Group> {
        let group = |name: &str, status: &str, detail: &str| {
            // Also one that waits for the person, as where it showed another
            // key: they did not disconnect it.
            let wanted = name == "local" || self.renews(name) || !self.read || status == "failed";
            let heard = |parked: &&Parked| parked.told && !parked.bar.projects.untold() && (parked.ready() || parked.lost() && wanted);
            let parked = self.others.get(name).filter(heard);
            // What it told last stands also where its list does not come.
            let listed = parked.is_some_and(|parked| parked.bar.projects.ready);
            let kept = self.kept.as_ref().filter(|_| wanted && !listed).and_then(|kept| kept.group(name, status, detail));
            let mut group = match (parked, kept) {
                // The one in front tells its own as soon as it does.
                (_, Some(kept)) if name == active.name() => kept,
                (parked, Some(kept)) => Group { unread: parked.and_then(|parked| parked.bar.projects.unread()), ..kept.until_told() },
                (Some(parked), None) => parked.bar.group(name, status, detail),
                (None, None) => Group { name: name.into(), status: status.into(), detail: detail.into(), ..Group::local() },
            };
            let route = if name == active.name() { Some(active) } else { parked.map(|parked| &parked.connection) };
            if let Some(route) = route {
                group.keeper = route.numbered_by();
            }
            // Its Bridge may say that it is there for a while after the way to
            // it broke.
            if status == "online" && route.is_some_and(|route| route.stale_for(BROKEN)) {
                (group.status, group.detail) = ("retrying".into(), "Retrying…".into());
            }
            group
        };
        let local = Group::local();
        let mut groups = vec![group(&local.name, &local.status, &local.detail)];
        // Until the computers were looked at there are those of the window
        // before this one.
        if !self.read {
            groups.extend(self.kept.iter().flat_map(Kept::names).filter(|name| *name != active.name()).map(|name| group(name, "connecting", "Connecting…")));
        }
        for machine in self.machines(active).iter().filter(|m| self.hosts.iter().any(|h| h.name == m.name)) {
            let (status, detail) = match &machine.link {
                Link::Online => ("online", format!("Online · {}", machine.address)),
                Link::Connecting => ("connecting", "Connecting…".into()),
                Link::Placing(now) => ("connecting", computers::step(*now)),
                Link::Retrying(_) => ("retrying", Computers::status(machine)),
                Link::Busy(what) => ("connecting", (*what).into()),
                Link::Failed(why) => ("failed", format!("Failed · {}", why.says)),
                Link::Offline | Link::Incoming | Link::Known(_) => ("offline", "Offline".into()),
            };
            groups.push(group(&machine.name, status, &detail));
        }
        if active.remote() && !groups.iter().any(|g| g.name == active.name()) {
            // Before they were looked at it is there, as it is in front.
            groups.push(match self.read {
                true => Group { name: active.name().into(), status: "removed".into(), detail: "Removed".into(), ..Group::local() },
                false => group(active.name(), "online", "Online"),
            });
        }
        groups
    }
}

impl Job {
    fn link(&self) -> Link {
        self.step.lock().unwrap_or_else(|e| e.into_inner()).map_or(Link::Connecting, Link::Placing)
    }
}

/// A computer's account, address and port: what it is called by in the
/// card. The rest of its route, as a key's path, stays out of sight.
fn address(host: &Computer) -> String {
    let Some(port) = host.port else { return host.address.clone() };
    let (account, at) = host.address.rsplit_once('@').map_or(("", host.address.as_str()), |(account, at)| (account, at));
    let account = if account.is_empty() { String::new() } else { format!("{account}@") };
    if at.contains(':') { format!("{account}[{at}]:{port}") } else { format!("{account}{at}:{port}") }
}

impl Viewer {
    /// The card of the computers, with one computer's row marked.
    pub(super) fn open_computers(&mut self, view: View, marked: Option<&str>) {
        if !self.main() {
            let marked = marked.map(str::to_owned);
            return self.have_main(view, false, move |main, view| main.open_computers(view, marked.as_deref()));
        }
        self.fleet.looks();
        // Since 0.30 a section of Settings.
        if self.settings_page().is_none_or(|(section, _)| section != crate::app::settings_screen::Section::Computers) {
            self.settings_section(view, "computers-and-phones");
        }
        let draft = self.computers.take().and_then(Computers::into_draft).or_else(|| self.computer_draft.take());
        let mut card = Computers::open(marked.map(str::to_owned), draft);
        card.map = computers::map::Map::open(self.last_network());
        card.look();
        self.computers = Some(card);
        self.tell_others(view);
        self.pressed = None;
        view.request_frame();
        self.tend_settings_pages(view);
    }

    /// Add a Computer…, wherever it was chosen: the page of the computers and
    /// phones, where the new one will stand, with the form over it.
    pub(super) fn open_add_computer(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, false, |main, view| main.open_add_computer(view));
        }
        self.have_computers(view);
        self.add_computer(view);
    }

    /// The page of the computers and phones in front, as it is where it is
    /// already.
    fn have_computers(&mut self, view: View) {
        if self.computers.as_ref().is_none_or(|card| card.inside.is_none()) {
            self.open_computers(view, None);
        }
    }

    /// The card's form, or a phone's code, opened from Settings' list
    /// stands over Settings; back on the list, Settings is there as it was.
    pub(super) fn computers_over_settings(&mut self, view: View, was_listing: bool) {
        let Some(card) = self.computers.as_ref().filter(|card| card.inside.is_some()) else { return };
        match (was_listing, card.listing()) {
            (true, false) => self.open_over_settings(setting_card::Over::Computer),
            (false, true) if self.over_settings == Some(setting_card::Over::Computer) => self.back_to_settings(view, setting_card::Over::Computer),
            _ => {}
        }
    }

    /// Add a Computer…, chosen in the page's "…": the form over Settings.
    pub(super) fn add_computer(&mut self, view: View) {
        let listing = self.computers.as_ref().is_some_and(Computers::listing);
        if let Some(card) = &mut self.computers {
            card.add();
        }
        self.computers_over_settings(view, listing);
        view.request_frame();
    }

    /// The menu of the computer button at the Sidebar's foot: the
    /// computers, the one in front ticked, each to go to; then what adds
    /// one, and Computers and Phones in Settings.
    pub(super) fn computers_menu(&self) -> super::menu::Menu {
        use super::menu::{Menu, Offer};
        let mut menu = Menu::new();
        for group in self.fleet.groups(&self.connection) {
            // One that was removed is no place to go.
            if group.status == "removed" {
                continue;
            }
            menu.choose(group.title(), group.name == self.connection.name(), Offer::GoTo(group.name.clone()));
            match group.status.as_str() {
                "offline" | "failed" => menu.key("Not connected"),
                "retrying" => menu.key("Retrying…"),
                "connecting" => menu.key("Connecting…"),
                _ => {}
            }
        }
        menu.rule();
        menu.add("Add a Computer…", Offer::AddComputer);
        menu.add("Connect a Phone…", Offer::Command(Command::PairPhone));
        menu.add("Computers and Phones…", Offer::Command(Command::Computers));
        menu
    }

    /// A press on the computer button: its menu, over it.
    pub(super) fn show_computers_menu(&mut self, view: View) {
        // What a menu lists is there as it opens: the page has them as they come.
        if self.fleet.looks() {
            return self.open_computers(view, None);
        }
        let menu = self.computers_menu();
        let over = self.bar.as_ref().and_then(|bar| bar.computers_button());
        self.offer_at(view, menu, over);
        if let Some(r) = over {
            self.menu_over(r);
        }
    }

    /// The "…" of the page's head: the buttons it had no room for.
    fn computers_folded(&mut self, view: View, under: Rect, add: bool, phone: bool) {
        let mut menu = super::menu::Menu::new();
        if add {
            menu.add("Add a Computer…", super::menu::Offer::AddComputer);
        }
        if phone {
            menu.add("Connect a Phone…", super::menu::Offer::Command(Command::PairPhone));
        }
        self.offer_at(view, menu, Some(under));
        // The "…" is at the head's end, as on every page's head.
        self.menu_to_end(under);
    }

    /// Leaves the computers for one of them: Settings goes where the card
    /// is its section, and the card with it.
    fn leave_computers(&mut self, view: View) {
        if self.computers.as_ref().is_some_and(|card| card.inside.is_some()) {
            self.close_settings(view, false);
        }
        if let Some(card) = self.computers.take() {
            self.computer_draft = card.into_draft();
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// Puts the card away. What was written for a new computer is there
    /// again the next time.
    pub(super) fn put_computers_away(&mut self, view: View) {
        // In Settings a form goes back to the list, and the list goes with
        // Settings, what was written kept.
        if let Some(card) = self.computers.as_mut().filter(|card| card.inside.is_some()) {
            if !card.listing() {
                card.show_list();
                self.computers_over_settings(view, false);
                view.request_frame();
                return;
            }
            if let Some(card) = self.computers.take() {
                self.computer_draft = card.into_draft();
            }
            self.close_settings(view, false);
        }
        if let Some(card) = self.computers.take() {
            self.computer_draft = card.into_draft();
        }
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    /// The card gets every event that is for what is in front.
    pub(super) fn computers_input(&mut self, view: View, event: &Event) -> bool {
        self.computers_event(view, event, false)
    }

    /// An event for the card: in Settings, Settings gives its list what is
    /// pressed in its place and the keys (`given`); its form and a phone's
    /// code are a card over Settings, and take every event.
    pub(super) fn computers_event(&mut self, view: View, event: &Event, given: bool) -> bool {
        let Some(card) = &mut self.computers else { return false };
        let inside = card.inside.is_some() && card.listing();
        if inside && !given && matches!(event, Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left | Event::Command(_) | Event::Drop { .. }) {
            return false;
        }
        match event {
            Event::Wake => {
                if card.wake(view) {
                    view.request_frame();
                }
                if let Some((id, also)) = card.joined() {
                    self.phone_joined(view, id, also);
                }
                return false;
            }
            Event::Command(number) => {
                match Command::numbered(*number) {
                    Some(Command::SelectAll) => card.select_all(),
                    Some(Command::Computers | Command::CloseTerminal) => self.put_computers_away(view),
                    // A history is never emptied out of sight.
                    Some(Command::ClearScrollback) => {}
                    Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                    Some(_) if inside => return false,
                    Some(_) => {
                        self.put_computers_away(view);
                        return false;
                    }
                }
                view.request_frame();
                return true;
            }
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Drop { .. } | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Focus(false) | Event::Visible(false) => {
                card.input(view, &Event::Left, &[], self.size, self.glyphs.scale);
                return false;
            }
            // Back from System Settings, perhaps.
            Event::Focus(true) => {
                card.look();
                view.request_frame();
                return false;
            }
            _ => return false,
        }
        let machines = self.fleet.machines(&self.connection);
        let listing = card.listing();
        let outcome = card.input(view, event, &machines, self.size, self.glyphs.scale);
        // Add a Computer… and a phone's code stand over Settings, and give
        // it back as it was.
        self.computers_over_settings(view, listing);
        if matches!(event, Event::Copy) && std::mem::take(&mut self.copy_wanted) {
            reply_text(&view.private_pasteboard_text().unwrap_or_default());
        }
        match outcome {
            computers::Outcome::Stay => {}
            computers::Outcome::Close => self.put_computers_away(view),
            computers::Outcome::Do(name, choice) => self.computer_choice(view, name, choice),
            computers::Outcome::Menu(name, under) => self.computer_menu(view, &name, under),
            computers::Outcome::Networks(under) => self.network_menu(view, under),
            computers::Outcome::Add { name, route, then } => self.fleet.run(view, name, Doing::Add(route, then)),
            computers::Outcome::Set { name, route, then } => self.fleet.run(view, name, Doing::Set(route, then)),
            computers::Outcome::Phone => self.pair_phone(view),
            computers::Outcome::All => self.update_computers(view),
            computers::Outcome::Change(change) => self.change_network(view, change),
            computers::Outcome::Changes(changes) => changes.into_iter().for_each(|change| self.change_network(view, change)),
            computers::Outcome::Remove(id) => self.ask_to_remove_phone(view, id),
            computers::Outcome::Folded { under, add, phone } => self.computers_folded(view, under, add, phone),
            computers::Outcome::SystemSettings(place) => {
                if let Err(why) = native::open_url(place) {
                    self.toast_failed(view, why);
                }
            }
        }
        true
    }

    /// Connect a Phone…, wherever it was chosen: the page of the computers
    /// and phones, where the new one will stand, and what connects it over
    /// it.
    pub(super) fn pair_phone(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, false, |main, view| main.pair_phone(view));
        }
        self.have_computers(view);
        let listing = self.computers.as_ref().is_some_and(Computers::listing);
        if let Some(card) = &mut self.computers {
            card.phone(view);
        }
        self.computers_over_settings(view, listing);
    }

    /// Brings Moonship on the computer in front up to date, on the page
    /// that tells how that goes.
    pub(super) fn update_computer(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, true, |main, view| main.update_computer(view));
        }
        let name = self.connection.name().to_owned();
        self.open_computers(view, Some(&name));
        self.computer_choice(view, name, Choice::Install);
    }

    /// Does what was chosen for a computer, on its row or in its menu.
    pub(super) fn computer_choice(&mut self, view: View, name: String, choice: Choice) {
        let machines = self.fleet.machines(&self.connection);
        let Some(machine) = machines.iter().find(|m| m.name == name) else { return };
        match choice {
            Choice::Show => {
                self.leave_computers(view);
                self.go_to_computer(view, name, Then::Show);
            }
            Choice::Edit => {
                let listing = self.computers.as_ref().is_some_and(Computers::listing);
                if let Some(card) = &mut self.computers {
                    card.edit(machine);
                }
                self.computers_over_settings(view, listing);
            }
            Choice::Connect => self.fleet.run(view, name, Doing::Connect),
            Choice::Install => self.fleet.run(view, name, Doing::Install),
            Choice::Disconnect => self.fleet.run(view, name, Doing::Disconnect),
            Choice::Cancel => self.fleet.stop(view, name),
            Choice::Remove => {
                let mut lines = if machine.link.comes() {
                    let here = picture::this();
                    vec![(Tone::Plain, format!("It can’t work on {here} any more.")), (Tone::Plain, picture::STILL_SIGNS_IN.to_owned())]
                } else {
                    vec![(Tone::Plain, "Its terminals keep running there.".to_owned())]
                };
                if machine.link.connected() && !machine.link.comes() {
                    lines.push((Tone::Plain, "It disconnects first.".to_owned()));
                }
                if self.browser_keeps(&name) {
                    lines.push((Tone::Lost, "Its pages here close, and its browser is signed out of every site.".to_owned()));
                }
                let words = Words { card: "remove-computer card", cancel: "cancel", accept: "remove" };
                let question = Question::new(words, format!("Remove “{}”?", Computers::title(machine)), lines, "Remove");
                self.ask(view, confirm::Matter::Remove(name), question);
            }
        }
        view.request_frame();
    }

    /// What came of the work on a computer: the card that waits for it
    /// hears, and a computer just added is shown.
    fn computer_done(&mut self, view: View, name: String, doing: Doing, result: Result<(), Trouble>) {
        let asked = if doing == Doing::Connect { self.fleet.asked.remove(&name) } else { None };
        match (&doing, &result) {
            (Doing::Add(..), Ok(())) => {
                let form = self.computers.as_mut().and_then(|card| card.form_for(&name)).or(self.computer_draft.as_mut().filter(|draft| draft.sent() == Some(&name)));
                let ticked = form.and_then(|form| form.set_up);
                self.set_up_with(view, &name, ticked);
            }
            (Doing::Remove, Ok(())) => self.not_owed(view, &name),
            _ => {}
        }
        match (doing, result) {
            (Doing::Add(..), Ok(())) if self.computers.as_ref().is_some_and(|card| card.waits_for(&name)) => {
                self.leave_computers(view);
                // There is nothing left to write for it.
                self.computer_draft = None;
                self.go_to_computer(view, name, Then::Show);
            }
            (Doing::Add(..), Ok(())) => {
                if self.computer_draft.as_ref().is_some_and(|draft| draft.sent() == Some(&name)) {
                    self.computer_draft = None;
                }
                if let Some(card) = &mut self.computers {
                    card.added(&name);
                }
            }
            (Doing::Set(..), Ok(())) => {
                if let Some(card) = self.computers.as_mut().filter(|card| card.waits_for(&name)) {
                    card.listed();
                }
                // Saved over Settings: Settings, as it was.
                self.computers_over_settings(view, false);
            }
            (doing @ (Doing::Add(..) | Doing::Set(..)), Err(trouble)) => {
                // One that never answered leaves the list again: where its
                // form was put away, nothing else says why.
                if matches!(doing, Doing::Add(..)) && !self.computers.as_ref().is_some_and(|card| card.waits_for(&name)) {
                    self.toast_failed(view, format!("{name} was not added. {}", trouble.says));
                }
                if let Some(form) = self.computers.as_mut().and_then(|card| card.form_for(&name)) {
                    form.failed(trouble);
                } else if let Some(draft) = self.computer_draft.as_mut().filter(|draft| draft.sent() == Some(&name)) {
                    draft.failed(trouble);
                }
            }
            // Over the page too, where it was asked for.
            (Doing::Disconnect, Err(trouble)) => self.toast_failed(view, format!("{name} did not disconnect. {}", trouble.says)),
            (Doing::Remove, Err(trouble)) => self.toast_failed(view, format!("{name} was not removed. {}", trouble.says)),
            (Doing::Connect, result) if name == "local" => self.keeper_begun(view, result.map_err(|trouble| trouble.says), asked),
            // In the main window its row says it, which others do not have.
            (Doing::Connect, Err(trouble)) if asked.is_some() => {
                self.failed_where_asked(view, asked, format!("{name} did not connect. {}", trouble.says));
            }
            // Its row says it, where the card is still there. The Sidebar's
            // line leads there, and the Agents page has a line for it too:
            // neither tells of one that has it now and does not answer yet.
            (Doing::Install, Err(trouble)) if self.computers.is_none() => {
                let seen = self.agents_card.is_some() || self.bar.as_ref().is_some_and(Bar::shows_others);
                if !(seen && self.fleet.updates.refused(&name)) {
                    self.toast_failed(view, trouble.says);
                }
            }
            _ => {}
        }
        view.request_frame();
    }

    /// The card, where it stands among the cards; its form over Settings
    /// is drawn after Settings, by `draw_over_settings`.
    pub(super) fn draw_computers(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        if self.over_settings() != Some(setting_card::Over::Computer) {
            self.draw_computers_card(view, marks);
        }
    }

    pub(super) fn draw_computers_card(&self, view: View, marks: &mut Vec<Mark<'_>>) {
        let Some(card) = &self.computers else { return };
        let machines = self.fleet.machines(&self.connection);
        if let Some(at) = card.draw(&machines, self.size, self.glyphs.scale, &self.theme, marks) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_computers(&self) -> String {
        let Some(card) = &self.computers else { return String::new() };
        card.describe(&self.fleet.machines(&self.connection), self.size, self.glyphs.scale)
    }

    pub(super) fn refresh_machines(&mut self, view: View) {
        if self.bar.is_none() {
            return;
        }
        let connecting = self.fleet.after.clone().filter(|visit| visit.from.is_none());
        // The first list has every computer in its place, before any of them
        // was heard.
        let first = self.main() && self.fleet.kept.is_none() && !self.fleet.rests;
        if first {
            self.fleet.kept = Some(Kept::load());
        }
        if self.fleet.poll(view, &self.connection) || first {
            self.update_groups(view);
            if self.computers.is_some() {
                view.request_frame();
            }
        }
        for host in &self.fleet.hosts {
            let bar = if host.name == self.connection.name() { self.bar.as_mut() } else { self.fleet.others.get_mut(&host.name).map(|parked| &mut parked.bar) };
            if bar.is_some_and(|bar| bar.projects.of(host.version)) {
                view.waker().wake();
            }
        }
        for (name, doing, result) in std::mem::take(&mut self.fleet.done) {
            self.computer_done(view, name, doing, result);
        }
        if let Some(visit) = connecting.filter(|_| self.fleet.after.is_none()) {
            self.not_reached(view, visit);
        }
        let due: Vec<_> = self
            .fleet
            .others
            .values_mut()
            .filter_map(|p| p.alerts.due(Instant::now()).map(|alert| (p.connection.clone(), alert)))
            .collect();
        for (route, alert) in due {
            self.deliver_alert(&route, alert);
        }
        self.tend_arriving(view);
        self.tend_set_ups(view);
        self.tell_others(view);
        if self.machine_blocked() && self.fleet.after.as_ref().is_some_and(|visit| visit.from.is_none()) {
            self.fleet.after = None;
        }
        if let Some(Visit { name, then, kept, until, begun, from }) = self.fleet.after.clone() {
            if !begun && !self.fleet.jobs.contains_key(&name) && self.fleet.sees_to(view, &name, kept) {
                if let Some(visit) = &mut self.fleet.after {
                    visit.begun = true;
                }
                if let Some(from) = from {
                    self.fleet.asked.insert(name.clone(), from);
                }
            }
            // Where another Keeper runs there, what is open here makes room
            // for the window in which this was asked for.
            let blocked = self.machine_blocked() && !(self.fleet.left_behind.is_some() && self.free_to_go(view, &name));
            // What was in front is found among the next Keeper's tabs by
            // their workspaces.
            let untold = name == self.connection.name() && self.fleet.others.get(&name).is_some_and(|parked| parked.bar.projects.untold());
            if blocked {
                if Instant::now() > until || !self.connection.stale() {
                    self.fleet.after = None;
                }
            } else if Instant::now() > until || kept && !self.answers(&name) && !self.fleet.jobs.contains_key(&name) && !self.fleet.renews(&name) {
                // It took too long, or the way was given up, or somebody
                // disconnected it.
                if let Some(visit) = self.fleet.after.take() {
                    self.not_reached(view, visit);
                }
            } else if !untold && !self.fleet.jobs.contains_key(&name) && self.activate(view, &name, None) && !self.awaits_projects(&then) {
                self.fleet.after = None;
                self.once_there(view, then);
            }
        }
    }
    pub(super) fn update_groups(&mut self, view: View) {
        let groups = if self.main() { self.fleet.groups(&self.connection) } else { vec![own::group(&self.connection)] };
        if let Some(bar) = &mut self.bar
            && bar.groups_changed(self.connection.name(), groups)
        {
            let Fleet { kept, others, read, .. } = &mut self.fleet;
            if let Some(kept) = kept.as_mut().filter(|_| *read) {
                let front = self.connection.name();
                let projects = |name: &str| if name == front { Some(&bar.projects) } else { others.get(name).map(|parked| &parked.bar.projects) };
                kept.hear(bar.listed_groups(), |name| projects(name).map(|projects| projects.to_keep()));
            }
            view.request_frame();
        }
    }

    /// A computer that somebody waited for does not answer, or cannot be
    /// connected to: why, where that is known, and the way to try it again.
    fn not_reached(&mut self, view: View, visit: Visit) {
        let machine = self.fleet.machines(&self.connection).into_iter().find(|machine| machine.name == visit.name);
        let why = match machine.map(|machine| machine.link) {
            Some(Link::Retrying(Some(trouble))) => trouble.while_retrying(),
            Some(Link::Failed(trouble)) => trouble.says,
            // The person let go of it meanwhile.
            Some(Link::Offline) => format!("{} is not connected.", visit.name),
            _ => match visit.name.as_str() {
                "local" if cfg!(target_os = "macos") => "This Mac does not answer.".to_owned(),
                "local" => "This computer does not answer.".to_owned(),
                name => format!("{name} does not answer."),
            },
        };
        self.opening_failed(view, &why);
        self.project_actions.again = Some((visit.name, visit.then));
    }

    /// The agent that waits first of all that do, on every computer that
    /// answers here or comes back.
    pub(super) fn waits_first(&self) -> Option<(Connection, u32)> {
        self.waits_among(|_, _, _| true)
    }

    /// The first of those that `may` be the one.
    pub(super) fn waits_among(&self, may: impl Fn(&Connection, &Bar, u32) -> bool) -> Option<(Connection, u32)> {
        let next = |route: &Connection, bar: &Bar| {
            let id = bar.attention().into_iter().find(|&id| may(route, bar, id))?;
            Some((!bar.needs_reply(id), route.clone(), id))
        };
        let current = self
            .bar
            .as_ref()
            .filter(|_| !self.connection.stale())
            .and_then(|bar| next(&self.connection, bar));
        let others = std::iter::once("local")
            .chain(self.fleet.hosts.iter().map(|h| h.name.as_str()))
            .filter_map(|name| {
                let p = self.fleet.others.get(name).filter(|p| self.fleet.listed(name, p))?;
                next(&p.connection, &p.bar)
            });
        current.into_iter().chain(others).min_by_key(|e| e.0).map(|(_, route, id)| (route, id))
    }

    /// This computer, whether it is in front or not.
    pub(super) fn local_bar(&self) -> Option<(&Connection, &Bar)> {
        if !self.connection.remote() {
            return Some((&self.connection, self.bar.as_ref()?));
        }
        let local = self.fleet.others.get("local").filter(|parked| parked.ready())?;
        Some((&local.connection, &local.bar))
    }

    pub(super) fn visit_terminal(&mut self, view: View, route: &Connection, id: u32) {
        if self.machine_blocked() || route.stale() && self.bar_at(route).is_none() {
            return;
        }
        // One that had it may have closed just before the press.
        self.see_windows(view);
        if let Some(there) = self.window_with(route.name(), id) {
            return self.lead(view, there, route.name(), move |there, view| {
                let route = there.connection.clone();
                there.visit_terminal(view, &route, id);
            });
        }
        if route.stale() {
            self.show_once_there(view, route.name(), id, false);
            return;
        }
        self.page_gives_way(view);
        if self.connection.same(route) {
            if self.bar.as_ref().is_some_and(|b| b.ids().contains(&id)) {
                self.look_at(view, id);
            }
        } else if self.fleet.bar(route).is_some() {
            self.activate(view, route.name(), Some(id));
        }
    }

    pub(super) fn visit_saved(&mut self, view: View, computer: &str, id: &str) {
        if self.machine_blocked() {
            return;
        }
        self.go_to_computer(view, computer.to_owned(), Then::Resume(id.to_owned()));
    }

    // A workspace opens on its last document or review. Explicit terminal
    // choices (including individual search hits) still select the shell.
    // With no tab of it open, its page asks what to do there: nothing is
    // started that was not asked for.
    pub(super) fn resume_workspace(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        // Another window may have reopened this while the search was up.
        match bar.projects.row_of(id).map(|ws| bar.workspace_terminal(ws)) {
            Some(Some(t)) => {
                self.look_at(view, t);
                self.restore_workspace(view, t);
            }
            _ => self.workspace_page(view, id),
        }
    }

    /// The page for new work of a workspace: of a project's own folder the
    /// project's, of any other the same with its folder chosen.
    pub(super) fn workspace_page(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.projects.row_of(id) else {
            // Deleted or taken off meanwhile, here or in another window.
            if !bar.projects.ready && bar.projects.error.is_some() {
                return self.say_unread(view);
            }
            return self.opening_failed(view, "This workspace is gone.");
        };
        if ws.main() && !ws.temp {
            let root = ws.root.clone();
            self.new_workspace_of(view, &root);
        } else {
            let id = ws.id.clone();
            self.new_work_at(view, &id);
        }
    }

    pub(super) fn activate(&mut self, view: View, name: &str, id: Option<u32>) -> bool {
        let Some(current) = &mut self.bar else {
            return false;
        };
        if name == self.connection.name() && !self.connection.stale() {
            view.request_frame();
            return true;
        }
        if !self
            .fleet
            .others
            .get(name)
            .is_some_and(|p| p.ready() && id.is_none_or(|id| p.bar.ids().contains(&id)))
        {
            return false;
        }
        let mut next = self.fleet.others.remove(name).unwrap();
        if let Some(id) = self.heard.take() {
            let _ = self.requests.send((Request::Focused { id, focused: false }, None));
        }
        current.look(None);
        current.browsers.sync(view, true, None, self.glyphs.scale, false);
        if current.browsers.active.is_some() {
            let _ = view.browser("focus-terminal");
        }
        current.point_at(None);
        for pane in &self.panes {
            current.park_reading(pane.id, pane.reading_position());
        }
        next.bar.inherit(current);
        if name == self.connection.name() {
            // The Core knows one Terminal in front for all windows. What was
            // in this one is by where it stood.
            if let Some(place) = current.front_place() {
                next.bar.bring_front(place);
            }
            // The pages of the browser are the window's own. The Terminals
            // they stood beside are gone, and their numbers others'.
            current.browsers.retain(|_| false);
            std::mem::swap(&mut next.bar.browsers, &mut current.browsers);
            // Which repositories are out is not told: what is open of them
            // waits for them here still.
            next.bar.projects.were_taken_out(current.projects.out_of(|_| true));
        }
        std::mem::swap(&mut self.connection, &mut next.connection);
        std::mem::swap(current, &mut next.bar);
        std::mem::swap(&mut self.requests, &mut next.requests);
        std::mem::swap(&mut self.trail, &mut next.trail);
        std::mem::swap(&mut self.alerts, &mut next.alerts);
        std::mem::swap(&mut self.told, &mut next.told);
        self.carry_over();
        if next.connection.name() == name {
            next.connection.retire();
        } else {
            self.fleet.others.insert(next.connection.name().to_owned(), next);
        }
        #[cfg(target_os = "linux")]
        {
            view.cancel_paste();
            view.set_desktop_commands(!self.connection.remote(), self.updater.is_some());
        }
        self.panes.clear();
        self.pressed = None;
        self.held = None;
        self.marked = Default::default();
        self.link = None;
        self.context = None;
        self.copied = Arc::default();
        self.foregrounds.clear();
        if std::mem::take(&mut self.copy_wanted) {
            reply_text("");
        }
        self.focused = 0;
        self.update_groups(view);
        if let Some(bar) = &mut self.bar {
            bar.lay_out(self.size, self.glyphs.scale);
        }
        if let Some(id) = id {
            self.select(view, id, true);
        } else {
            self.show(view);
        }
        if self.main() {
            self.hear(view);
        }
        true
    }

    /// Does what a press in the list was for.
    pub(super) fn list_action(&mut self, view: View, action: Action) {
        // What tidies the list is its own.
        let Some(action) = self.tidy_action(view, action) else { return };
        let Some(action) = self.led_away(view, action) else { return };
        // The computer button opens its menu: nothing else changes until
        // something in it is chosen.
        if action == Action::Computers {
            return self.show_computers_menu(view);
        }
        // Nor does what is said of Moonship on the others.
        if action == Action::Others {
            return self.press_others(view);
        }
        if action == Action::OthersAway {
            return self.put_others_away(view);
        }
        // A look into a drawer leaves everything as it is.
        if let Some(bar) = &mut self.bar {
            match &action {
                Action::Fold { computer, project } => {
                    bar.turn_drawer(computer, project);
                    return view.request_frame();
                }
                Action::Older { computer, project } => {
                    bar.show_older(computer, project);
                    return view.request_frame();
                }
                Action::Team { computer, terminal } => {
                    bar.unfold_team(computer, *terminal);
                    return view.request_frame();
                }
                // Its name opens it as well, wherever that leads.
                Action::Project { computer, project, .. } => bar.open_drawer(computer, project),
                _ => {}
            }
        }
        // Any other row, or what opens another surface, leaves the page in
        // the middle; a look at a plan does not (0.31).
        if !matches!(action, Action::Usage(_) | Action::Awake) {
            self.close_middle(view);
        }
        self.fleet.after = None;
        // Over a narrow window, the list goes once something is chosen; its
        // own button puts it away below, and would only bring it back.
        if action != Action::Hide && let Some(bar) = &mut self.bar {
            bar.peek(false);
        }
        if !matches!(action, Action::Hide | Action::Notice) {
            self.set_aside();
        }
        self.leave_new_work(view, &action);
        match action {
            Action::Hide => self.toggle_sidebar(view),
            Action::New => self.new_selected_workspace(view),
            Action::Search => self.handle(view, Event::Command(Command::GoToTerminal as isize)),
            Action::Computers => self.show_computers_menu(view),
            Action::Settings => self.toggle_settings(view),
            // What the bar's end says of updates: every computer's.
            Action::Agents => drop(self.settings_section(view, "updates")),
            // A chip opens the usage popover over it, or points it there.
            Action::Usage(at) => self.open_usage(view, at),
            Action::Task(index) => self.open_task_row(view, index),
            Action::CanWork => self.handle(view, Event::Command(Command::ContinueConversation as isize)),
            Action::Servers => self.search(view, crate::app::finder::Scope::Servers),
            Action::Awake => self.open_awake(view),
            Action::Notice => self.open_notice(view),
            Action::Temp(computer) => self.new_work_without_project(view, &computer, None),
            Action::Coming { computer, id } => self.open_on_its_way(view, &computer, &id),
            Action::Add { computer, project } => self.go_to_computer(view, computer, Then::StartIn(project)),
            Action::Work { computer, workspace } => self.go_to_computer(view, computer, Then::Work(workspace)),
            Action::Folder(name) => self.go_to_computer(view, name, Then::Folder),
            Action::Open { computer, workspace, .. } if self.resume_page(view, &computer, &workspace) => {}
            Action::Open { computer, terminal: Some(id), .. } => {
                if self.show_on(view, &computer, id) {
                    self.restore_workspace(view, id);
                } else {
                    self.show_once_there(view, &computer, id, true);
                }
            }
            Action::Open { computer, workspace, terminal: None } => self.visit_saved(view, &computer, &workspace),
            // The page for what comes next, where nothing of it is open.
            Action::Project { computer, project, terminal: None } => match project.as_str() {
                "" => self.new_work_without_project(view, &computer, None),
                _ => self.go_to_computer(view, computer, Then::StartIn(project)),
            },
            Action::Project { computer, terminal: Some(terminal), .. } | Action::Agent { computer, terminal } | Action::Helper { computer, terminal } => {
                if !self.show_on(view, &computer, terminal) {
                    self.show_once_there(view, &computer, terminal, false);
                }
            }
            Action::Member { computer, terminal, step } => self.go_to_member(view, &computer, terminal, step),
            Action::Starting(id) => self.open_start(view, id),
            Action::Fold { .. } | Action::Older { .. } | Action::Team { .. } | Action::Done { .. } | Action::Snooze { .. } | Action::Shelf { .. } | Action::Archived | Action::AskAgain(_) | Action::Recover { .. } | Action::Filter | Action::Bell | Action::PullRequests | Action::Tasks | Action::Put { .. } | Action::Read { .. } | Action::ReadAll | Action::See(_) | Action::LetGo | Action::BlocksPresses | Action::ChosenMenu | Action::Others | Action::OthersAway => {}
        }
        view.request_frame();
    }

    /// Shows a Terminal of a computer that is connected.
    pub(super) fn show_on(&mut self, view: View, computer: &str, id: u32) -> bool {
        if computer == self.connection.name() && !self.connection.stale() {
            let there = self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&id));
            if there {
                self.look_at(view, id);
            }
            return there;
        }
        self.activate(view, computer, Some(id))
    }

    /// Whether a computer that does not answer for the moment does so again
    /// by itself: the way to it is being renewed, as after a change of the
    /// network. The main window looks after the ways.
    fn comes_back(&self, computer: &str) -> bool {
        let away = match computer == self.connection.name() {
            true => self.told && lost(&self.connection),
            false => self.fleet.others.get(computer).is_some_and(Parked::lost),
        };
        self.main() && away && self.fleet.renews(computer)
    }

    /// Shows a Terminal of a computer that comes back, once it is there. A
    /// press on it counts as one on a computer that is yet to be connected:
    /// the window says meanwhile that it connects, and whatever is pressed
    /// next takes it back.
    pub(super) fn show_once_there(&mut self, view: View, computer: &str, id: u32, as_left: bool) {
        let heard = self.route_of(computer).zip(self.list_named(computer)).filter(|_| self.comes_back(computer));
        let heard = heard.map(|(route, bar)| (route.numbered_by(), bar.workspace_of(id).map(|ws| ws.id.clone())));
        // One that was not heard since the window is there goes by what it
        // told before; one that waits for the person is connected to by their
        // press.
        let told = || self.bar.as_ref().filter(|_| self.main())?.told_last(computer, id);
        let Some((keeper, workspace)) = heard.or_else(told) else { return };
        self.go_to_computer(view, computer.to_owned(), Then::Terminal { id, keeper, workspace, as_left });
    }

    /// Goes to what a notification of a computer tells of, which was pressed
    /// outside the window: once that answers, where it comes back.
    pub(super) fn go_to_told(&mut self, view: View, computer: &str, notice: &Read) {
        if self.machine_blocked() {
            return;
        }
        if self.go_to(view, computer) {
            self.go_to_notice(view, notice);
        } else {
            self.told_once_there(view, computer, notice);
        }
    }

    /// Goes to what a notification of a computer that comes back tells of,
    /// once it is there. Whether it is one.
    pub(super) fn told_once_there(&mut self, view: View, computer: &str, notice: &Read) -> bool {
        let Some(route) = self.route_of(computer).filter(|_| self.comes_back(computer)) else { return false };
        self.go_to_computer(view, computer.to_owned(), Then::Told { notice: Box::new(notice.clone()), keeper: route.numbered_by() });
        true
    }

    /// Shows a computer that is connected.
    pub(super) fn go_to(&mut self, view: View, name: &str) -> bool {
        self.activate(view, name, None)
    }

    /// What is in front makes room, as for a row of the list: a page of the
    /// middle ends, a file waits in its tab, and what is written for new work
    /// is on the next page for it. All of it is of the computer in front, and
    /// a page would have the keys of what comes over it.
    pub(super) fn leave_front(&mut self, view: View) {
        self.leave_pages(view);
        self.set_aside();
    }

    /// The pages make room for what has the keys beside them.
    pub(super) fn leave_pages(&mut self, view: View) {
        self.close_middle(view);
        self.page_gives_way(view);
    }

    /// Goes to a computer, connecting to it first if it has to. New work in
    /// a project of one that is not there opens at once: its page says so,
    /// and has the way to it.
    pub(super) fn go_to_computer(&mut self, view: View, name: String, then: Then) {
        if let Then::StartIn(project) = &then
            && self.work_away(view, &name, project)
        {
            return;
        }
        let kept = then.kept();
        self.go_for(view, name, then, kept, None);
    }

    /// Goes once more to one that was not reached. The person asks for the way
    /// itself now: it is begun also where they let go of that computer.
    pub(super) fn go_again(&mut self, view: View, name: String, then: Then) {
        let kept = then.kept() && self.fleet.connected(&name) == Some(true);
        self.go_for(view, name, then, kept, None);
    }

    /// The same for a person in the window of its own `from`.
    fn go_for(&mut self, view: View, name: String, then: Then, kept: bool, from: Option<View>) {
        if name != self.connection.name() {
            // It leads to the page of new work, or may.
            if then.asks_projects() || matches!(then, Then::Loose(_)) {
                self.page_from_here(&name);
            }
            self.leave_front(view);
        }
        self.fleet.after = None;
        let there = self.activate(view, &name, None);
        if there && !self.awaits_projects(&then) {
            return self.once_there(view, then);
        }
        let begun = there || self.fleet.sees_to(view, &name, kept);
        self.fleet.awaits(view, Visit { name, then, kept, until: Instant::now() + VISIT, begun, from });
        self.refresh_machines(view);
    }

    /// Whether the computer in front has yet to tell the projects that what
    /// is asked of it is about, as one that was just connected to has.
    fn awaits_projects(&self, then: &Then) -> bool {
        then.asks_projects() && self.bar.as_ref().is_some_and(|bar| bar.projects.untold())
    }

    /// Whether the Terminals in front have their numbers from this Keeper.
    fn numbers_of(&self, keeper: &str) -> bool {
        self.connection.numbered_by() == keeper
    }

    fn once_there(&mut self, view: View, then: Then) {
        match then {
            Then::Show => {}
            Then::StartIn(project) => self.new_workspace_of(view, &project),
            Then::Resume(workspace) => self.resume_workspace(view, &workspace),
            Then::Work(workspace) => self.workspace_page(view, &workspace),
            Then::Folder => self.want_folder(view),
            Then::Loose(folder) => {
                let computer = self.connection.name().to_owned();
                self.new_work_without_project(view, &computer, folder.as_deref());
            }
            Then::Delete(workspace) => self.delete_workspace(view, &workspace),
            Then::Pull(row, review) => self.open_pull_of(view, *row, review),
            Then::Opened { label, id } => self.go_to_opened(view, label, id),
            Then::SignIn(root) => self.sign_in_to_github(view, &root),
            Then::Given(folder) => self.open_folder(view, &folder),
            Then::Terminal { id, keeper, workspace, as_left } => {
                let there = self.numbers_of(&keeper) && self.bar.as_ref().is_some_and(|bar| bar.ids().contains(&id));
                match workspace {
                    _ if there => {
                        self.look_at(view, id);
                        if as_left {
                            self.restore_workspace(view, id);
                        }
                    }
                    Some(workspace) => self.resume_workspace(view, &workspace),
                    None => {}
                }
            }
            Then::Told { mut notice, keeper } => {
                if !self.numbers_of(&keeper) {
                    notice.terminal = 0;
                }
                self.go_to_notice(view, &notice);
            }
        }
        self.arrived();
    }

    pub(super) fn machine_blocked(&self) -> bool {
        self.bar.is_none()
            || self.screen.is_some()
            || self.setting_up.is_some()
            || self.confirmation.is_some()
            || self.finding.is_some()
            || self.agent_picker.is_some()
            || self.agents_card.is_some()
            || self.tasks_page.is_some()
            || self.pulls_page.is_some()
            || self.renaming.is_some()
            || self.changes.is_some()
            || self.computers.is_some()
    }
}

impl Viewer {
    /// All windows go by one way to a computer. The main one looks after the
    /// computers, and says here how it goes to each. One of its own whose
    /// computer has another way since, as another Keeper runs there, goes
    /// over to that with what is open in it, after the main one.
    pub(super) fn tend_ways(&mut self, view: View) {
        if self.main() {
            return windows::reach(|| self.fleet.reach(&self.connection, self.keeper_word(), self.tabs_are_back()));
        }
        let name = self.connection.name().to_owned();
        let Some(way) = windows::way(&name).filter(|way| !way.same(&self.connection)) else { return };
        let begun = self.fleet.next.as_ref().is_some_and(|(line, _)| line.route.same(&way)) || self.fleet.bar(&way).is_some();
        if !begun {
            self.terminals_ended(view, &self.connection.clone());
            let line = way.line(&view.own_waker());
            windows::goes_over(view, line.clone());
            self.fleet.go_over(view, line);
        }
        let Some(holds) = self.bar.as_ref().map(|bar| bar.window_holds().clone()) else { return };
        // A page or question in front holds it up, as in the main one.
        let blocked = self.machine_blocked();
        if self.fleet.there(view, &way, &holds) && !blocked && self.activate(view, &name, None) {
            windows::went_over(view);
            view.waker().wake();
        }
    }

    /// Whether nothing holds the main window up on its way over to the next
    /// Keeper of a computer. What is left open here makes room, as for a row
    /// of the list, where a person has a window of its own of that computer
    /// before them, which goes on only once this one does.
    pub(super) fn free_to_go(&mut self, view: View, computer: &str) -> bool {
        if self.machine_blocked() && windows::front_beside(view, computer).is_some() {
            self.put_away_cards(view);
            (self.confirmation, self.finding, self.agent_picker, self.computers) = (None, None, None, None);
            self.leave_front(view);
        }
        !self.machine_blocked()
    }

    /// Has a computer connected again, or this one's Keeper begun, for a
    /// person who asked for that: in this window, or in the one of its own
    /// `from`, which then hears why it could not be.
    pub(super) fn connect(&mut self, view: View, name: String, from: Option<View>) {
        if name == "local" {
            self.start_keeper(view);
        } else if name == self.connection.name() {
            self.go_for(view, name.clone(), Then::Show, false, from);
        } else {
            self.fleet.run(view, name.clone(), Doing::Connect);
        }
        if let Some(from) = from && self.fleet.jobs.contains_key(&name) {
            self.fleet.asked.insert(name, from);
        }
    }
}

impl Viewer {
    /// A scheduled task's row: its last run's conversation, in its
    /// Terminal where that is open, else as Resume a Conversation opens it
    /// (0.31). A task that never ran opens Scheduled Tasks at it.
    fn open_task_row(&mut self, view: View, index: usize) {
        if let Some(task) = self.bar.as_ref().and_then(|bar| bar.tasks.get(index)).cloned() {
            self.open_run(view, task);
        }
    }

    pub(super) fn open_run(&mut self, view: View, task: TaskLine) {
        let computer = self.connection.name().to_owned();
        if task.terminal.is_some_and(|terminal| self.show_on(view, &computer, terminal)) {
            return;
        }
        if task.session.is_empty() {
            return self.open_task(view, task.id, None);
        }
        let conversation = crate::app::conversations::Conversation {
            agent: task.agent.clone(),
            id: task.session.clone(),
            title: task.name.clone(),
            folder: task.folder.clone(),
            chat: task.chat,
            ..Default::default()
        };
        self.resume_conversation(view, self.connection.clone(), conversation, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(state: &str, detail: &str) -> Computer {
        Computer { name: "workbench".into(), address: "someone@workbench.lan".into(), port: None, route: "someone@workbench.lan".into(), state: state.into(), detail: detail.into(), version: None }
    }

    /// The window beside a computer that told a project once, before the
    /// computers were looked at (`none`) or as `host` is now.
    fn fleet(host: Option<Computer>) -> Fleet {
        Fleet { read: host.is_some(), hosts: host.into_iter().collect(), kept: Some(Kept::of_one("workbench")), ..Fleet::default() }
    }

    fn told(fleet: &Fleet, front: &Connection) -> Option<(String, String, usize)> {
        fleet.groups(front).into_iter().find(|group| group.name == "workbench").map(|group| (group.status, group.detail, group.rows.len()))
    }

    #[test]
    fn a_computer_keeps_its_places_until_the_person_lets_go_of_it() {
        let here = Connection::new(None, false);
        let status = |fleet: &Fleet| told(fleet, &here).map(|(status, _, rows)| (status, rows > 0));
        let is = |status: &str, stays: bool| Some((status.to_owned(), stays));
        // Before the computers were looked at, and while each has yet to be
        // heard.
        assert_eq!(status(&fleet(None)), is("connecting", true));
        for (state, says) in [("online", "connecting"), ("connecting", "connecting"), ("retrying", "retrying")] {
            assert_eq!(status(&fleet(Some(saved(state, "")))), is(says, true), "{state}");
        }
        // It showed another key: it waits for the person, and says why.
        let refused = fleet(Some(saved("offline", "Host key verification failed.")));
        assert_eq!(status(&refused), is("failed", true));
        assert!(told(&refused, &here).unwrap().1.starts_with("Failed · "));
        // They disconnected it, or do so now.
        assert_eq!(status(&fleet(Some(saved("offline", "")))), is("offline", false));
        // Off the list, it is in none.
        let mut removed = fleet(Some(saved("retrying", "")));
        removed.hosts.clear();
        assert_eq!(status(&removed), None);
    }

    /// Its projects wait for new work in all that time, also once the person
    /// disconnected it and the list has nothing of it any more: choosing one
    /// leads to its connection.
    #[test]
    fn new_work_can_begin_in_a_project_of_a_computer_that_does_not_answer() {
        use crate::app::new_work::{Aim, find::{Finder, Within}, says::{Asked, Who}, world::Link};
        let (here, known) = (Connection::new(None, false), super::super::begins::Known::default());
        let front = Bar::new(Default::default());
        for (state, link, end) in [("offline", Link::Off, "Not connected"), ("retrying", Link::Off, "Not connected"), ("online", Link::Connecting, "Connecting…")] {
            let mut fleet = fleet(Some(saved(state, "")));
            let groups = fleet.groups(&here);
            fleet.kept.as_mut().unwrap().hear(&groups, |_| None);
            assert_eq!(told(&fleet, &here).unwrap().2 > 0, state != "offline", "{state}");
            let world = super::super::begins::world(&here, Some(&front), &fleet, &known);
            let there = world.find("workbench").unwrap();
            assert!(there.link == link && !there.older(), "{state}");
            let mut aim = Aim::at("local");
            let rows = Finder::new(Within::All, "").rows(&aim, &world);
            assert_eq!(rows.iter().map(|row| (row.name.as_str(), row.computer.as_str(), row.end.as_str())).collect::<Vec<_>>(), [("notes", "workbench", end)], "{state}");
            aim.project("workbench", &there.projects().next().unwrap().root);
            let says = aim.says(&world, &Asked::default(), &Who::default());
            if link == Link::Off {
                assert_eq!((says.words.as_str(), aim.next(&says, &Who::default()).map(|(words, _)| words)), ("Not connected.", Some("Connect".to_owned())));
            }
        }
        // Nothing is left of one that is no computer of the person's any more.
        let mut removed = fleet(Some(saved("offline", "")));
        removed.hosts.clear();
        let groups = removed.groups(&here);
        removed.kept.as_mut().unwrap().hear(&groups, |_| None);
        assert!(removed.told_last("workbench").is_none());
    }

    #[test]
    fn a_computer_in_front_that_was_not_heard_yet_shows_what_it_told_last() {
        let there = Connection::new(Some(crate::bridge::Destination::other("workbench")), false);
        // In its own place, before and after the computers were looked at,
        // and once.
        for fleet in [fleet(None), fleet(Some(saved("online", "")))] {
            let groups = fleet.groups(&there);
            assert_eq!(groups.iter().filter(|group| group.name == "workbench").count(), 1);
            assert_eq!(groups[0].name, "local");
            assert!(told(&fleet, &there).is_some_and(|(.., rows)| rows > 0));
        }
    }
}
