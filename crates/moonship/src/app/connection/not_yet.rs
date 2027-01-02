//! Not there yet, because …: what keeps a window from the Core of a computer,
//! from the start of the App on (ADR-0094). Whoever waits for a line to it, or
//! for an answer, tells it here and goes on trying. What lasts is said in the
//! window, in one sentence, and goes by itself with the first answer.
use super::*;
use crate::{
    cli::Tabs,
    runtime::Unusable,
    sys::{self, Pid},
};
use std::{
    collections::VecDeque,
    io::{Read, Write},
    os::fd::AsRawFd,
    sync::Condvar,
};

/// What takes less is over before a person could read of it.
const SAID_AFTER: Duration = Duration::from_secs(2);
/// From then on somebody may want to show another what was tried.
pub const DETAILS_AFTER: Duration = Duration::from_secs(10);
/// An answer that takes longer may be one that takes long: a Core is asked
/// something small beside it, and has this long again to answer that.
const ASKS_AFTER: Duration = Duration::from_secs(5);
const ANSWERS: Duration = Duration::from_secs(5);
/// One that told nothing for this long hangs. Whoever waits looks once a second,
/// and so that is known by the time at which the window says that none answers.
const HANGS: Duration = Duration::from_secs(8);
/// A Keeper begins another Core at once, and more slowly only where they end
/// again and again. So this long without one, or this many one after the
/// other while somebody waits, is a Core that keeps ending.
const WITHOUT: Duration = Duration::from_secs(1);
const FALLS: u32 = 2;
/// Who waits looks this often what it is that it waits for.
const LOOKS: Duration = Duration::from_secs(1);
/// How long one that is ended has to leave its report.
const LEAVES: Duration = Duration::from_secs(2);
/// The first pause after something that could not be done, and the longest:
/// where a line is missing, and where the Core says why the tabs are not back.
const PAUSE: Duration = Duration::from_millis(50);
const LONGEST: Duration = Duration::from_secs(1);
const ASKED_AGAIN: Duration = Duration::from_secs(30);
/// How long it is said at least that the tabs are asked for, after a press.
const SEEN: Duration = Duration::from_millis(500);
/// How much of what was tried is kept, and of the log is given along.
const TRIED: usize = 40;
const LOG_LINES: usize = 40;

/// What is in the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// There is no line, or none that is answered.
    Silent,
    /// Its Core ends as soon as it has begun, again and again.
    Ends,
    /// The folder in which the programs of Moonship meet.
    Folder(Unusable),
    /// It does not begin.
    Start(String),
}

impl Why {
    /// What an attempt to reach this computer's Moonship failed for.
    fn of(e: &io::Error) -> Self {
        use io::ErrorKind::*;
        match (Unusable::of(e), e.kind()) {
            (Some(folder), _) => Why::Folder(folder.clone()),
            (None, NotFound | ConnectionRefused | ConnectionReset | NotConnected | BrokenPipe | UnexpectedEof | TimedOut | WouldBlock) => Why::Silent,
            (None, _) => Why::Start(crate::store::words(e)),
        }
    }
}

/// What the window says while the Core of a computer is not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Why(Why),
    /// The tabs are on their way.
    Bringing,
    /// The Core says why they are not back.
    Refused(String),
}

impl std::fmt::Display for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Said::Why(Why::Silent) => write!(f, "Moonship’s background program does not answer. Trying again…"),
            Said::Why(Why::Ends) => write!(f, "Moonship’s background program keeps ending. Starting it again…"),
            Said::Why(Why::Folder(folder)) => write!(f, "{folder}. Trying again…"),
            Said::Why(Why::Start(why)) => write!(f, "Moonship’s background program does not start: {why}. Trying again…"),
            Said::Bringing => write!(f, "Bringing your tabs back…"),
            Said::Refused(why) => write!(f, "Your tabs are not back yet: {}. Trying again…", why.trim_end_matches('.')),
        }
    }
}

/// How far the tabs of before are that the App brings back as it opens.
#[derive(Debug, Default)]
enum Back {
    /// They are back, or nobody asked for them here.
    #[default]
    Done,
    /// Since when they are asked for, without an answer.
    Asked(Instant),
    Refused(String),
}

/// What a person can do about it beside waiting, once it lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offers {
    Nothing,
    /// Show somebody else what was tried.
    Details,
    /// Have a Core that runs and answers nothing ended: another begins.
    Anew,
}

/// Which Core there was as somebody looked last.
#[derive(Default)]
struct Cores {
    last: Option<(Pid, u64)>,
    /// Since when that one has answered nothing.
    silent_since: Option<Instant>,
    /// How many others came since somebody waits.
    falls: u32,
    none_since: Option<Instant>,
}

#[derive(Default)]
struct State {
    trouble: Option<(Why, Instant)>,
    back: Back,
    /// A person pressed what needs the Core: they read at once why it is not
    /// done.
    pressed: bool,
    /// The button that asks for the tabs again was pressed.
    hurried: bool,
    /// Since when the small question beside one that is not answered is open.
    asked: Option<Instant>,
    /// It answered that, and so is at work: not asked again before.
    calm_until: Option<Instant>,
    cores: Cores,
    /// What was tried and what came of it, each with its second since 1970,
    /// and how often in a row.
    tried: VecDeque<(u64, String, u32)>,
    /// The version the Core told last, and what it said beside it.
    version: Option<String>,
    /// Who asks for the tabs now, by number: one that asked before gives up.
    asker: u64,
}

#[derive(Default)]
pub struct NotYet {
    /// Whether anything of this is to go with an answer. Every answer asks,
    /// also the one to each key that is typed. It changes under the lock of
    /// what it is about alone: else what comes in between would stay said, and
    /// no answer would take it away.
    minds: AtomicBool,
    state: Mutex<State>,
    changed: Condvar,
    /// The windows onto the computer, each by the number of its line: also by
    /// another way than the one that something of this was learned on.
    windows: Mutex<Vec<(u64, Waker)>>,
}

/// What keeps one way to this computer from its Core keeps them all.
pub(super) fn of(host: Option<&bridge::Destination>) -> Arc<NotYet> {
    static HERE: OnceLock<Arc<NotYet>> = OnceLock::new();
    // Each test is a program of its own there.
    if host.is_some() || cfg!(test) { Arc::default() } else { HERE.get_or_init(Arc::default).clone() }
}

impl NotYet {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The same, where something is noted that the next answer takes away.
    fn minding(&self) -> MutexGuard<'_, State> {
        let state = self.state();
        self.minds.store(true, Ordering::Release);
        state
    }

    /// What is in the way, and since when somebody waits. That stays as long
    /// as nothing is answered, whatever it turns out to be. Whether it is
    /// something else than before.
    fn trouble(&self, why: Why, since: Instant) -> bool {
        let mut state = self.minding();
        let since = state.trouble.as_ref().map_or(since, |(_, before)| since.min(*before));
        let changed = state.trouble.as_ref().is_none_or(|(before, _)| *before != why);
        state.trouble = Some((why, since));
        changed
    }

    /// Notes what was tried. The same again is counted.
    fn tried(&self, what: String) {
        let mut state = self.state();
        let now = crate::core::seconds();
        if let Some((at, last, times)) = state.tried.back_mut()
            && *last == what
        {
            (*at, *times) = (now, *times + 1);
            return;
        }
        if state.tried.len() == TRIED {
            state.tried.pop_front();
        }
        state.tried.push_back((now, what, 1));
    }

    /// Something was answered: nothing is in the way. Whether that was said.
    fn answered(&self) -> bool {
        if !self.minds.load(Ordering::Acquire) {
            return false;
        }
        let mut state = self.state();
        self.minds.store(false, Ordering::Release);
        let (said, had) = (state.said(), state.trouble.take().is_some());
        (state.asked, state.calm_until, state.pressed) = (None, None, false);
        state.cores = Cores { last: state.cores.last, ..Cores::default() };
        drop(state);
        if had {
            self.tried("it answers".into());
        }
        said.is_some()
    }

    /// Waits as long as `pause`, or until somebody will not wait: whether
    /// that was so.
    fn pause(&self, pause: Duration) -> bool {
        let state = self.state();
        let (mut state, _) = self.changed.wait_timeout_while(state, pause, |state| !state.hurried).unwrap_or_else(std::sync::PoisonError::into_inner);
        std::mem::take(&mut state.hurried)
    }

    /// Whether the tabs that were open are yet to come, and no list without
    /// them is to be shown.
    fn asked_for(&self) -> bool {
        matches!(self.state().back, Back::Asked(_))
    }

    fn back(&self, back: Back) {
        let mut state = self.state();
        state.pressed &= matches!(back, Back::Asked(_));
        state.back = back;
        drop(state);
        self.changed.notify_all();
        self.wake();
    }

    fn windows(&self) -> MutexGuard<'_, Vec<(u64, Waker)>> {
        self.windows.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A window is onto the computer from now on, until it is not.
    pub(super) fn told_to(&self, line: u64, waker: &Waker) {
        self.windows().push((line, waker.clone()));
    }

    pub(super) fn told_no_more(&self, line: u64) {
        self.windows().retain(|(number, _)| *number != line);
    }

    fn wake(&self) {
        self.windows().iter().for_each(|(_, waker)| waker.wake());
    }

    /// Which Core of `keeper` runs now: whether they end again and again.
    fn ends(&self, keeper: Pid) -> bool {
        let last = self.state().cores.last;
        let runs = |&(pid, started): &(Pid, u64)| sys::process(pid).is_some_and(|process| process.started == started);
        // Read beside the lock: there may be a hundred programs to look at. The
        // file names one that got as far as to answer, and a system that does
        // not list a program's children leaves that.
        let core = |pid: &Pid| sys::arguments(*pid).last().is_some_and(|last| last == "core");
        let now = last.filter(runs).or_else(|| {
            let named = std::fs::read_to_string(Runtime::locate().pid_file()).ok().and_then(|text| text.trim().parse().ok());
            let core = named.filter(core).or_else(|| sys::children(keeper).into_iter().find(core))?;
            Some((core, sys::process(core)?.started))
        });
        let mut state = self.minding();
        let cores = &mut state.cores;
        match now {
            Some(_) => {
                let other = cores.last != now;
                cores.falls += u32::from(cores.last.is_some() && other);
                cores.silent_since = cores.silent_since.filter(|_| !other).or_else(|| Some(Instant::now()));
                (cores.last, cores.none_since) = (now, None);
            }
            None => {
                cores.none_since.get_or_insert_with(Instant::now);
                cores.silent_since = None;
            }
        }
        cores.falls >= FALLS || cores.none_since.is_some_and(|since| since.elapsed() >= WITHOUT)
    }
}

/// Whether the window has said for a while that no Core of this computer
/// answers, or that each ends as it begins. Another version may have one that
/// does.
pub fn none_came() -> bool {
    of(None).state().none_came()
}

impl State {
    fn none_came(&self) -> bool {
        matches!(&self.trouble, Some((Why::Silent | Why::Ends, since)) if since.elapsed() >= DETAILS_AFTER)
    }

    fn said(&self) -> Option<Said> {
        let lasts = |since: Instant| self.pressed || since.elapsed() >= SAID_AFTER;
        match (&self.trouble, &self.back) {
            (Some((why, since)), _) if lasts(*since) => Some(Said::Why(why.clone())),
            (_, Back::Asked(since)) if lasts(*since) => Some(Said::Bringing),
            (_, Back::Refused(why)) => Some(Said::Refused(why.clone())),
            _ => None,
        }
    }

    /// How long it is until the Core that runs is one that hangs: it has not
    /// answered even something small for as long as a person is told of
    /// nothing better, and is older than one that may still be beginning, which
    /// its Keeper looks after (ADR-0092).
    fn hangs_in(&self) -> Option<Duration> {
        let (_, started) = matches!(&self.trouble, Some((Why::Silent, _))).then_some(self.cores.last)??;
        let (silent, ran) = (self.cores.silent_since?.elapsed(), Duration::from_secs(crate::core::seconds()).saturating_sub(Duration::from_micros(started)));
        Some(HANGS.saturating_sub(silent).max(crate::keeper::has_to_serve().saturating_sub(ran)))
    }

    fn since(&self) -> Option<Instant> {
        match (&self.trouble, &self.back) {
            (Some((_, since)), _) | (None, Back::Asked(since)) => Some(*since),
            _ => None,
        }
    }
}

impl Connection {
    /// What the window says of this computer: that it is not there yet, and
    /// why, once that lasts.
    pub fn not_yet(&self) -> Option<Said> {
        self.0.not_yet.state().said()
    }

    /// The same for a press on what needs the computer, which cannot wait: as
    /// soon as anything is in the way, and it stands in the window from then
    /// on.
    pub fn not_yet_for_a_press(&self) -> Option<Said> {
        let mut state = self.0.not_yet.state();
        state.pressed = state.since().is_some();
        state.said()
    }

    /// What is offered beside it once it lasts, and when the window has
    /// something else to say.
    pub fn not_yet_offers(&self) -> (Offers, Option<Duration>) {
        let state = self.0.not_yet.state();
        let Some(waits) = state.since().map(|since| since.elapsed()) else { return (Offers::Nothing, None) };
        let hangs = state.hangs_in();
        let left = [Some(SAID_AFTER.saturating_sub(waits)), Some(DETAILS_AFTER.saturating_sub(waits)), hangs];
        let next = left.into_iter().flatten().filter(|left| !left.is_zero()).min();
        let offers = match waits >= DETAILS_AFTER {
            true if hangs == Some(Duration::ZERO) => Offers::Anew,
            true => Offers::Details,
            false => Offers::Nothing,
        };
        (offers, next)
    }

    /// Ends the Core of this computer that hangs. Its Keeper begins another,
    /// which has everything as the Keeper has it, and the programs in the
    /// Terminals run on. What was tried is kept beside the reports of crashes, on
    /// a Mac with where it hangs. Elsewhere the system makes a report with that in
    /// it of a program that it is told to abort; on a Mac it would say of each,
    /// before all windows, that Moonship "quit unexpectedly". Where it does not go
    /// by that it is ended.
    pub fn end_core(&self) {
        let yet = &self.0.not_yet;
        let mut state = yet.state();
        let Some(core) = state.cores.last.filter(|_| !self.remote() && state.hangs_in() == Some(Duration::ZERO)) else { return };
        // Nothing to press while it goes.
        state.cores.silent_since = None;
        drop(state);
        let route = self.clone();
        std::thread::spawn(move || {
            let (pid, started) = core;
            let lives = || sys::process(pid).is_some_and(|process| process.started == started);
            if lives() && sys::arguments(pid).last().is_some_and(|last| last == "core") {
                route.0.not_yet.tried(format!("its Core, process {pid}, is ended, as it does not answer"));
                let words = route.details();
                #[cfg(target_os = "macos")]
                let words = [words, crate::crash::stands(pid)].join("\n");
                crate::crash::note("core-hung", pid, &words);
                if cfg!(not(target_os = "macos")) {
                    let _ = sys::signal_process(pid, sys::SIGABRT);
                    let until = Instant::now() + LEAVES;
                    while lives() && Instant::now() < until {
                        std::thread::sleep(PAUSE);
                    }
                }
                if lives() {
                    let _ = sys::signal_process(pid, sys::SIGKILL);
                }
            }
            route.0.not_yet.wake();
        });
    }

    /// Whether no Core can begin, of whatever version: there is no room on the
    /// disk, its folder cannot be used, or the system says why not.
    pub fn none_begins(&self) -> bool {
        self.no_room() || matches!(self.not_yet(), Some(Said::Why(Why::Folder(_) | Why::Start(_))))
    }

    /// Whether the tabs that were open come still, so that nothing may be
    /// taken from their not being there.
    pub fn tabs_to_come(&self) -> bool {
        !matches!(self.0.not_yet.state().back, Back::Done)
    }

    /// Returns once the App has the tabs, or knows why not.
    pub fn wait_for_tabs(&self) {
        let yet = &self.0.not_yet;
        drop(yet.changed.wait_while(yet.state(), |state| matches!(state.back, Back::Asked(_))));
    }

    /// Waits a moment where they are still to come. Whether it did.
    pub(super) fn awaits_tabs(&self) -> bool {
        let asked = self.0.not_yet.asked_for();
        if asked {
            let yet = &self.0.not_yet;
            drop(yet.changed.wait_timeout_while(yet.state(), LOOKS / 4, |state| matches!(state.back, Back::Asked(_))));
        }
        asked
    }

    /// Asks for the tabs again now.
    pub fn hurry_tabs(&self) {
        self.0.not_yet.state().hurried = true;
        self.0.not_yet.changed.notify_all();
    }

    /// There is no line, or the one there was broke. Somebody waits for one
    /// since then.
    pub(super) fn missed(&self, e: &io::Error, since: Instant) {
        // Of one that ended, or gave way to another, the window says more.
        if self.ended() || self.retired() {
            return;
        }
        let why = match self.0.keeper.get() {
            // Its folder went from under a Keeper that runs.
            Some(keeper) if !self.remote() && keeper.lives() && !Runtime::locate().dir.exists() => Why::Folder(Unusable { dir: Runtime::locate().dir, why: "it is not there".into() }),
            _ => Why::of(e),
        };
        self.0.not_yet.tried(format!("no line: {}", crate::store::words(e)));
        // One that hangs for long enough takes no line any more either.
        if let Some(keeper) = self.keeper_here() {
            self.0.not_yet.ends(keeper.pid);
        }
        if self.0.not_yet.trouble(why, since) {
            self.0.not_yet.wake();
        }
    }

    /// The Keeper of this computer, where the window is onto that.
    fn keeper_here(&self) -> Option<bridge::Keeper> {
        if self.remote() { None } else { self.0.keeper.get().copied().or_else(|| bridge::Keeper::current().ok()) }
    }

    /// Something came from it.
    pub fn answers(&self) {
        if self.0.not_yet.answered() {
            self.0.not_yet.wake();
        }
    }

    /// An answer is waited for since then, and none came. The Core may be at
    /// work with this one thing: only one that leaves a small question beside
    /// it open too does not answer, or one that is not there at all.
    fn waits(&self, since: Instant) {
        let yet = &self.0.not_yet;
        let mut found = None;
        // What is in the window is of before, and nothing new is told.
        if let Some(lost) = self.lost_since().filter(|_| self.disconnected()) {
            found = Some((Why::Silent, lost));
        }
        if since.elapsed() >= ASKS_AFTER && self.leaves_open(since) {
            found = Some((Why::Silent, since));
        }
        if self.keeper_here().is_some_and(|keeper| yet.ends(keeper.pid)) {
            found = Some((Why::Ends, found.map_or(since, |(_, before)| since.min(before))));
        }
        if let Some((why, since)) = found
            && yet.trouble(why.clone(), since)
        {
            yet.tried(if why == Why::Ends { "its Core ends again and again" } else { "no answer" }.into());
            self.0.not_yet.wake();
        }
    }

    /// Asks it something small on a line of its own, once, however many wait.
    /// Whether that stays without an answer for long as well.
    fn leaves_open(&self, since: Instant) -> bool {
        let yet = &self.0.not_yet;
        let mut state = yet.minding();
        if state.calm_until.is_some_and(|until| Instant::now() < until) {
            return false;
        }
        if let Some(asked) = state.asked {
            return asked.elapsed() >= ANSWERS;
        }
        state.asked = Some(Instant::now());
        drop(state);
        let asked = self.stream(false).and_then(|mut on| {
            on.writes_within(Some(LOOKS))?;
            wire::send(&mut on, &Request::CoreVersion.encode())?;
            Ok(on)
        });
        match asked {
            Ok(on) => {
                yet.tried("asked it which version it is".into());
                let route = self.clone();
                std::thread::spawn(move || route.hears_version(on));
            }
            // There is not even a line: that is noted with why.
            Err(e) => {
                yet.state().asked = None;
                self.missed(&e, since);
            }
        }
        false
    }

    /// Waits for the answer to that, however long it takes: who asked for more
    /// may have given up by then, and the window says still that none comes.
    fn hears_version(&self, mut on: UnixStream) {
        let told = wire::receive(&mut on, wire::MAX_FRAME).ok().and_then(|answer| Reply::decode(&answer));
        let mut state = self.0.not_yet.state();
        state.asked = None;
        // The Core that it was asked of ended: the next one is asked anew.
        let Some(told) = told else { return };
        // This version has come up, though the tabs are long in coming and the
        // list with them.
        if !self.remote() {
            crate::update::back::answered();
        }
        if let Reply::Text { text } = told {
            state.version = Some(text);
        }
        // It is at work, and comes to the rest.
        state.calm_until = Some(Instant::now() + ASKS_AFTER);
        state.cores.silent_since = None;
        let silent = state.trouble.take_if(|(why, _)| *why == Why::Silent).is_some();
        drop(state);
        if silent {
            self.0.not_yet.tried("it answers".into());
            self.0.not_yet.wake();
        }
    }

    /// The App opens: reaches the Core of its computer, beginning one where
    /// none runs, and has it bring back the tabs that were open. It goes on
    /// until both are done, whatever is in the way, and no list is shown
    /// before the tabs are back, or the Core said why they are not. `opens` is
    /// told of the first line on which they are, and before that of the first
    /// thing that went wrong: the window does not wait for the rest.
    pub fn begins(&self, opens: impl Fn(Option<UnixStream>)) {
        let (yet, since) = (&self.0.not_yet, Instant::now());
        let (mut looked, mut pause, mut refused) = (self.remote(), PAUSE, LONGEST);
        let number = {
            let mut state = yet.state();
            state.asker += 1;
            state.asker
        };
        loop {
            if yet.state().asker != number {
                return;
            }
            // Those of a Keeper that ended meanwhile come back with the next
            // one, which the window begins.
            if self.ended() || self.retired() {
                return yet.back(Back::Done);
            }
            // A Keeper that begins on a full disk cannot write down which it is.
            if self.no_room() && Runtime::locate().is_full() {
                yet.pause(ROOM);
                continue;
            }
            let core = match self.remote() {
                true => self.stream(true),
                false => cli::local_connection(true).and_then(|core| core.ok_or_else(|| io::ErrorKind::NotConnected.into())),
            };
            // A Core of another login that holds no tab gives way to one of
            // this.
            if core.is_ok() && !std::mem::replace(&mut looked, true) {
                let gave_way = crate::again::end_empty();
                crate::codex::login::watch(crate::again::elsewhere().is_none());
                if gave_way {
                    continue;
                }
            }
            // Whom that leads to, as far as it is known before it is asked.
            let keeper = if self.remote() { None } else { bridge::Keeper::current().ok() };
            let failed = match core.map(|core| self.patient(core)) {
                Err(e) => (e, since),
                Ok(mut core) => match cli::ask_for_tabs(&mut core, self.shell(&crate::settings::current())) {
                    Ok(Tabs::Back) if !self.remote() && !self.stands(keeper, &core.0) => (io::ErrorKind::UnexpectedEof.into(), Instant::now()),
                    Ok(Tabs::Back) => {
                        self.has_room();
                        self.answers();
                        yet.back(Back::Done);
                        return opens(Some(core.0));
                    }
                    // All else there is can be shown.
                    Ok(Tabs::Refused(why)) => {
                        self.has_room();
                        self.answers();
                        yet.tried(format!("the tabs are not back: {why}"));
                        yet.back(Back::Refused(why));
                        opens(Some(core.0));
                        let hurried = yet.pause(refused);
                        refused = (2 * refused).min(ASKED_AGAIN);
                        if hurried {
                            // Whoever pressed sees that they are asked for,
                            // also where the same answer comes at once.
                            yet.back(Back::Asked(Instant::now()));
                            yet.state().pressed = true;
                            yet.wake();
                            std::thread::sleep(SEEN);
                        }
                        continue;
                    }
                    Err(e) => (e, Instant::now()),
                },
            };
            match failed {
                (e, _) if sys::is_full(&e) && !self.remote() => self.wait_for_room(),
                (e, since) => self.missed(&e, since),
            }
            opens(None);
            yet.pause(pause);
            pause = (2 * pause).min(LONGEST);
        }
    }

    /// Whether the Keeper whose Core said on this line that the tabs are back is
    /// there to have them, where `before` was named as it was asked. That of one
    /// that is just ending has all of them still, says so and ends. One that ends
    /// after this is known to have: the window goes over to the next, which brings
    /// them back.
    fn stands(&self, before: Option<bridge::Keeper>, line: &UnixStream) -> bool {
        match cli::answered_by(line, before) {
            Ok(Some(keeper)) => *self.0.keeper.get_or_init(|| keeper) == keeper,
            // None that runs is named, as on a full disk.
            Ok(None) => true,
            Err(_) => false,
        }
    }

    /// Marks the tabs as on their way, before anything of the window asks.
    pub fn brings_tabs_back(&self) {
        self.0.not_yet.back(Back::Asked(Instant::now()));
    }

    /// A Keeper was begun under an open window, and its Core says why the tabs
    /// are not back: asked again, beside all that can be shown.
    pub fn asks_again_for_tabs(why: String) {
        let route = Connection::new(None, false);
        route.0.not_yet.back(Back::Refused(why));
        std::thread::spawn(move || {
            route.0.not_yet.pause(LONGEST);
            route.begins(|_| {});
        });
    }

    /// One that is to follow the Keeper that ended does not begin, for that.
    pub fn does_not_begin(e: &io::Error) {
        Connection::new(None, false).missed(e, Instant::now());
    }

    /// Waits for the first that comes on `stream`, or for its end, as long as
    /// that takes: what comes later on it comes when something is new, and is
    /// not waited for.
    pub fn awaits_first(&self, stream: &UnixStream) {
        let since = Instant::now();
        let mut comes = [sys::PollFd { fd: stream.as_raw_fd(), events: sys::POLLIN, revents: 0 }];
        while let Ok(0) = sys::poll(&mut comes, LOOKS) {
            self.waits(since);
        }
    }

    /// Why nothing that needs this computer can be done now, in the words of
    /// the window. Not where the tabs alone are missing.
    pub fn says_why_not(&self) -> Option<String> {
        let Some(Said::Why(why)) = self.not_yet() else { return None };
        Some(match self.host() {
            Some(host) => format!("{} does not answer. Retrying…", host.name),
            None => Said::Why(why).to_string(),
        })
    }

    /// Who reads from it or writes to it waits as long as it takes, and that
    /// is told here.
    pub fn patient(&self, stream: UnixStream) -> Patient {
        // Where that cannot be set the other end is gone already, and nothing
        // is waited for.
        let _ = stream.reads_within(Some(LOOKS));
        let _ = stream.writes_within(Some(LOOKS));
        Patient(stream, self.clone())
    }

    /// The Core said that it is this version, which the details tell.
    pub fn runs(&self, version: &str) {
        self.0.not_yet.state().version = Some(version.to_owned());
    }

    /// Asks the Core that runs which version it is, and returns what it says
    /// beside that, as where it runs in the place of another that could not.
    /// Never on the window's thread.
    pub fn what_runs(&self) -> io::Result<Option<String>> {
        let mut core = self.stream(false)?;
        core.reads_within(Some(ANSWERS))?;
        // One of long ago does not know the question.
        let Reply::Text { text } = cli::exchange(&mut core, &Request::CoreVersion)? else { return Ok(None) };
        self.runs(&text);
        Ok(text.split_once('\n').map(|(_, why)| why.trim().to_owned()).filter(|why| !why.is_empty()))
    }

    /// What somebody who can help is to read: both programs, what was tried
    /// and came of it, and the end of the log. Never on the window's thread.
    pub fn details(&self) -> String {
        use std::fmt::Write as _;
        use std::os::unix::fs::MetadataExt as _;
        let (mut text, runtime) = (String::new(), Runtime::locate());
        let state = self.0.not_yet.state();
        let (said, since) = (state.said(), state.since().map(|since| since.elapsed().as_secs()));
        if let Some(said) = said {
            let _ = writeln!(text, "{said}\nFor {} seconds, at {}.\n", since.unwrap_or_default(), clock(crate::core::seconds()));
        }
        let system = if cfg!(target_os = "macos") { "macOS" } else { "Linux" };
        let _ = writeln!(text, "Moonship {}, on {system}", crate::update::Version::current());
        let _ = writeln!(text, "its background program: {}", state.version.as_deref().map_or("did not say which version it is".to_owned(), |told| format!("Moonship {}", told.trim())));
        let tried: Vec<String> = state
            .tried
            .iter()
            .map(|(at, what, times)| if *times > 1 { format!("{}  {what}, {times} times", clock(*at)) } else { format!("{}  {what}", clock(*at)) })
            .collect();
        drop(state);
        if let Some(host) = self.host() {
            let _ = writeln!(text, "on {}, whose link is {}", host.name, host.state());
        } else {
            let runs = |file: std::path::PathBuf| match std::fs::read_to_string(&file) {
                Err(e) => format!("not known: {}", crate::store::words(&e)),
                Ok(pid) => match pid.trim().parse().ok().and_then(sys::process) {
                    Some(process) => format!("{}, since {}", pid.trim(), clock(process.started / 1_000_000)),
                    None => format!("{}, which has ended", pid.trim()),
                },
            };
            let _ = writeln!(text, "its Keeper: {}\nits Core: {}", runs(runtime.keeper_pid_file()), runs(runtime.pid_file()));
            let folder = match runtime.dir.symlink_metadata() {
                Ok(meta) => format!("mode {:o}, of user {}", meta.mode() & 0o7777, meta.uid()),
                Err(e) => crate::store::words(&e),
            };
            let _ = writeln!(text, "its folder: {}, {folder}", runtime.dir.display());
        }
        let _ = writeln!(text, "\nWhat was tried:\n{}", if tried.is_empty() { "nothing that failed".to_owned() } else { tried.join("\n") });
        if !self.remote() {
            let _ = writeln!(text, "\nThe end of its log:\n{}", end_of(&runtime.log()).unwrap_or_else(|e| crate::store::words(&e)));
            if let Some(report) = crate::crash::newest() {
                let lines: Vec<&str> = report.lines().take(LOG_LINES).collect();
                let _ = writeln!(text, "\nAs its window ended last:\n{}", lines.join("\n"));
            }
        }
        text
    }
}

/// The time of day at `at`, by this computer's clock.
fn clock(at: u64) -> String {
    let second = (at as i64 + sys::utc_offset(at)).rem_euclid(24 * 3600);
    format!("{:02}:{:02}:{:02}", second / 3600, second / 60 % 60, second % 60)
}

/// The last lines of a log, however long it is.
fn end_of(log: &std::path::Path) -> io::Result<String> {
    use std::io::{Seek as _, SeekFrom};
    const MOST: u64 = 64 * 1024;
    let mut file = std::fs::File::open(log)?;
    let from = file.metadata()?.len().saturating_sub(MOST);
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(MOST).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let lines: Vec<&str> = text.lines().skip(usize::from(from > 0)).collect();
    Ok(lines[lines.len().saturating_sub(LOG_LINES)..].join("\n"))
}

/// A line on which somebody waits for answers, without an end: the Core may be
/// at work, and what was asked is never asked twice for that.
pub struct Patient(pub UnixStream, Connection);

impl Patient {
    fn until<T>(&mut self, mut does: impl FnMut(&mut UnixStream) -> io::Result<T>) -> io::Result<T> {
        let since = Instant::now();
        loop {
            match does(&mut self.0) {
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => self.1.waits(since),
                done => return done,
            }
        }
    }
}

impl Read for Patient {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.until(|stream| stream.read(buf))?;
        if read > 0 {
            self.1.answers();
        }
        Ok(read)
    }
}

impl Write for Patient {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.until(|stream| stream.write(buf))
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A way to this computer on which somebody waits since that long ago.
    fn waits(why: Why, since: Duration) -> Connection {
        let route = Connection::new(None, false);
        route.0.not_yet.trouble(why, Instant::now() - since);
        route
    }

    #[test]
    fn each_thing_in_the_way_is_said_in_one_sentence_once_it_lasts() {
        let folder = Unusable { dir: "/run/moonship".into(), why: "other users can write in it".into() };
        for (why, words) in [
            (Why::Silent, "Moonship’s background program does not answer. Trying again…"),
            (Why::Ends, "Moonship’s background program keeps ending. Starting it again…"),
            (Why::Folder(folder), "Moonship cannot use its folder /run/moonship: other users can write in it. Trying again…"),
            (Why::Start("Text file busy".into()), "Moonship’s background program does not start: Text file busy. Trying again…"),
        ] {
            assert_eq!(waits(why.clone(), SAID_AFTER).not_yet().unwrap().to_string(), words);
            assert_eq!(waits(why.clone(), SAID_AFTER).says_why_not().unwrap(), words);
            // What is over in a moment is not told, but to whoever pressed.
            let soon = waits(why, Duration::from_millis(100));
            assert_eq!((soon.not_yet(), soon.says_why_not()), (None, None));
            assert_eq!(soon.not_yet_for_a_press().unwrap().to_string(), words);
            assert_eq!(soon.not_yet().unwrap().to_string(), words);
        }
    }

    /// A Keeper whose socket was cleared away makes another, and has five
    /// seconds for that in each try to reach it.
    #[test]
    fn what_has_no_socket_is_told_of_while_its_keeper_is_waited_for() {
        crate::alone::alone(|_| {
            let runtime = Runtime::locate();
            runtime.ensure_private().unwrap();
            let _lives = crate::lives::take(&runtime).unwrap().unwrap();
            let (route, began) = (Connection::new(None, false), Instant::now());
            let (trying, tries) = (route.clone(), Arc::new(AtomicBool::new(true)));
            let goes_on = tries.clone();
            std::thread::spawn(move || trying.reconnect(|| goes_on.load(Ordering::Acquire)));
            let told = crate::patience::found(|| route.not_yet_for_a_press());
            assert!(began.elapsed() < Duration::from_secs(5), "told after {:?}", began.elapsed());
            assert_eq!(told, Some(Said::Why(Why::Silent)));
            tries.store(false, Ordering::Release);
        });
    }

    /// One that may still be beginning is its Keeper's to end, and one that is
    /// at work with something long answers what is small.
    #[test]
    fn a_core_that_came_up_and_answers_nothing_any_more_can_be_ended() {
        let minute = crate::keeper::has_to_serve();
        let since = |ran: Duration| (Duration::from_secs(crate::core::seconds()) - ran).as_micros() as u64;
        let hangs = |why: Why, ran: Duration, silent: Duration| {
            let route = waits(why, DETAILS_AFTER);
            let mut state = route.0.not_yet.state();
            (state.cores.last, state.cores.silent_since) = (Some((1, since(ran))), Some(Instant::now() - silent));
            drop(state);
            route.not_yet_offers()
        };
        assert_eq!(hangs(Why::Silent, 2 * minute, HANGS), (Offers::Anew, None));
        let near = |left: Option<Duration>, wanted: Duration| left.is_some_and(|left| left <= wanted && left + Duration::from_secs(2) > wanted);
        let (offers, next) = hangs(Why::Silent, 2 * minute, HANGS / 2);
        assert!(offers == Offers::Details && near(next, HANGS / 2), "{next:?}");
        let (offers, next) = hangs(Why::Silent, minute / 2, HANGS);
        assert!(offers == Offers::Details && near(next, minute / 2), "{next:?}");
        // Each that ends again and again leaves its own report.
        assert_eq!(hangs(Why::Ends, 2 * minute, HANGS), (Offers::Details, None));
    }

    #[test]
    fn the_window_is_told_when_there_is_something_else_to_say_and_nothing_once_it_answers() {
        let near = |left: Option<Duration>, wanted: Duration| left.is_some_and(|left| left <= wanted && left + Duration::from_secs(1) > wanted);
        let (offers, next) = waits(Why::Silent, Duration::ZERO).not_yet_offers();
        assert!(offers == Offers::Nothing && near(next, SAID_AFTER), "{next:?}");
        let (offers, next) = waits(Why::Silent, SAID_AFTER).not_yet_offers();
        assert!(offers == Offers::Nothing && near(next, DETAILS_AFTER - SAID_AFTER), "{next:?}");
        let route = waits(Why::Silent, DETAILS_AFTER);
        assert_eq!(route.not_yet_offers(), (Offers::Details, None));
        assert!(route.0.not_yet.state().none_came() && !waits(Why::Silent, SAID_AFTER).0.not_yet.state().none_came());
        assert!(!waits(Why::Start("its disk is full".into()), DETAILS_AFTER).0.not_yet.state().none_came());
        // It turns out to be something else, which is waited for since then.
        route.0.not_yet.trouble(Why::Ends, Instant::now());
        assert_eq!((route.not_yet(), route.not_yet_offers()), (Some(Said::Why(Why::Ends)), (Offers::Details, None)));
        route.answers();
        assert_eq!((route.not_yet(), route.not_yet_offers()), (None, (Offers::Nothing, None)));
        // A press of before says nothing of what comes later.
        route.0.not_yet.trouble(Why::Silent, Instant::now());
        assert_eq!(route.not_yet(), None);
    }

    #[test]
    fn tabs_on_their_way_and_tabs_that_are_refused_are_said_and_keep_no_press() {
        let route = Connection::new(None, false);
        assert!(!route.tabs_to_come());
        route.0.not_yet.back(Back::Asked(Instant::now() - SAID_AFTER));
        assert_eq!(route.not_yet().unwrap().to_string(), "Bringing your tabs back…");
        route.0.not_yet.back(Back::Refused("the file cannot be read.".into()));
        assert_eq!(route.not_yet().unwrap().to_string(), "Your tabs are not back yet: the file cannot be read. Trying again…");
        assert_eq!((route.tabs_to_come(), route.says_why_not()), (true, None));
        route.0.not_yet.back(Back::Done);
        assert_eq!((route.not_yet(), route.tabs_to_come()), (None, false));
        // Who pressed as they were on their way hears nothing of a later break.
        route.0.not_yet.back(Back::Asked(Instant::now()));
        assert_eq!(route.not_yet_for_a_press(), Some(Said::Bringing));
        route.0.not_yet.back(Back::Done);
        route.0.not_yet.trouble(Why::Silent, Instant::now());
        assert_eq!(route.not_yet(), None);
    }

    #[test]
    fn whoever_waits_for_the_tabs_goes_on_once_they_are_back_or_refused() {
        for back in [Back::Done, Back::Refused("no".into())] {
            let route = Connection::new(None, false);
            route.brings_tabs_back();
            let waiting = route.clone();
            let waited = std::thread::spawn(move || waiting.wait_for_tabs());
            assert!(route.awaits_tabs() && !waited.is_finished());
            route.0.not_yet.back(back);
            waited.join().unwrap();
            assert!(!route.awaits_tabs());
        }
    }

    #[test]
    fn an_error_is_said_as_what_it_is() {
        use io::ErrorKind::*;
        for kind in [NotFound, ConnectionRefused, ConnectionReset, NotConnected, BrokenPipe, UnexpectedEof, TimedOut] {
            assert_eq!(Why::of(&kind.into()), Why::Silent, "{kind:?}");
        }
        let folder = Unusable { dir: "/run/moonship".into(), why: "it is not a folder".into() };
        assert_eq!(Why::of(&io::Error::new(PermissionDenied, folder.clone())), Why::Folder(folder));
        assert_eq!(Why::of(&io::Error::other(cli::LOGIN_ENDED)), Why::Start(cli::LOGIN_ENDED.into()));
    }

    /// One waits in vain at the very moment in which another one is answered,
    /// as where a Core ends and the next is there at once: whichever of the two
    /// comes first, the next answer takes away what was said.
    #[test]
    fn nothing_stays_said_that_no_answer_takes_away() {
        use std::sync::atomic::AtomicU32;
        let yet = Arc::new(NotYet::default());
        let (round, done) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        // Each takes a moment, and on a computer with no room for both at once
        // as long as the system lets one of them go on alone.
        const ROUNDS: u32 = 200_000;
        let most = Instant::now() + Duration::from_secs(3);
        let answers = std::thread::spawn({
            let (yet, round, done) = (yet.clone(), round.clone(), done.clone());
            move || {
                for n in 1..=ROUNDS {
                    while round.load(Ordering::Acquire) < n {
                        std::hint::spin_loop();
                    }
                    if round.load(Ordering::Acquire) == u32::MAX {
                        return;
                    }
                    yet.answered();
                    done.store(n, Ordering::Release);
                }
            }
        });
        let mut stays = 0;
        for n in (1..=ROUNDS).take_while(|_| Instant::now() < most) {
            // Something was in the way before.
            yet.trouble(Why::Silent, Instant::now());
            round.store(n, Ordering::Release);
            yet.trouble(Why::Ends, Instant::now());
            while done.load(Ordering::Acquire) != n {
                std::hint::spin_loop();
            }
            yet.answered();
            stays += u32::from(yet.state().trouble.take().is_some());
        }
        round.store(u32::MAX, Ordering::Release);
        answers.join().unwrap();
        assert_eq!(stays, 0, "so often it stays said");
    }

    #[test]
    fn the_same_again_is_counted_and_the_oldest_goes() {
        let route = Connection::new(None, false);
        for n in 0..TRIED + 5 {
            route.0.not_yet.tried(format!("try {n}"));
            route.0.not_yet.tried(format!("try {n}"));
        }
        let state = route.0.not_yet.state();
        assert_eq!((state.tried.len(), state.tried[0].1.as_str(), state.tried[0].2), (TRIED, "try 5", 2));
    }

    #[test]
    fn of_a_long_log_the_last_lines_are_given() {
        let log = std::env::temp_dir().join(format!("moonship-not-yet-{}", std::process::id()));
        let lines = |from: usize, to: usize| (from..to).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        std::fs::write(&log, lines(0, 3)).unwrap();
        assert_eq!(end_of(&log).unwrap(), lines(0, 3));
        std::fs::write(&log, lines(0, 20_000)).unwrap();
        assert_eq!(end_of(&log).unwrap(), lines(20_000 - LOG_LINES, 20_000));
        std::fs::remove_file(&log).unwrap();
        assert!(end_of(&log).is_err());
    }
}
