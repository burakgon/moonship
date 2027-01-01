//! How a Core comes up (ADR-0092). Everything that a person runs goes on
//! without one, and nobody reaches it. So each Core that is begun says when it
//! serves. One that does not get there is ended, one that ends before it has
//! served for a while has fallen, and where three fell in a row the next one
//! goes another way: told of it, so that it leaves what it can begin without,
//! and then as the version before. Where nothing helps, the program is begun
//! again now and then, for as long as it takes.
use super::*;
use crate::before::{self, Before};
use crate::update::{Version, back};

/// How often a way is tried.
const TRIES: u32 = 3;

/// Where nothing helps, one in this many is told to leave the layout out. Those
/// before that did fell like the others, so it is hardly for that, and one that
/// comes up without has lost the names and Splits of the tabs.
const TOLD: u32 = 10;

/// For tests only: how long a Core may take to serve, how long it has to serve
/// then, and how long the Keeper rests where nothing helps, in milliseconds.
const TEST: &str = "MOONSHIP_TEST_RISE";

/// How long a computer may take to go down at most. A Mac said it eleven seconds
/// before it ended the first program, and waits longer where a service of its
/// own does not end.
const GOES_DOWN: Duration = Duration::from_secs(300);

/// What the next Core is begun as.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Way {
    /// The program, with all that is handed to it.
    Whole,
    /// The same, and it is told how many fell.
    Told,
    /// The version before, from where its program still stands.
    Before(PathBuf),
    /// Nothing helped: now and then as `Whole`, and a few times as `Told`. Where
    /// the version before could not be begun, it is asked again each time.
    Last,
}

pub(super) struct Rise {
    /// How long a Core has until it serves. One with 150 Terminals of 20,000
    /// lines each took 1.2 s: one that is not there after a minute hangs.
    within: Duration,
    /// How long it has to serve until it has come up.
    serves: Duration,
    /// How long the Keeper waits for each next one where nothing helps.
    pub(super) rests: Duration,
    way: Way,
    /// How many fell in a row, and how many of those on this way.
    pub(super) falls: u32,
    tries: u32,
    /// Whether the version before fell as well.
    before_fell: bool,
    /// When the next one is begun, where that waits. Not a timer of the queue:
    /// where the system refused that, there never was a Core again.
    pub(super) next: Option<Instant>,
    /// The file they were of: another one in its place begins anew.
    of: Option<handoff::Which>,
    /// Whether it was said that there is no program to begin one from.
    gone: bool,
    /// Since when this computer goes down.
    pub(super) down: Option<Instant>,
}

/// How long a Core has to serve until it has come up.
pub fn has_to_serve() -> Duration {
    Rise::new().serves
}

impl Rise {
    pub(super) fn new() -> Self {
        let told = std::env::var(TEST).ok().filter(|_| cfg!(debug_assertions)).unwrap_or_default();
        let mut told = told.split(' ').map(|ms| ms.parse().ok().map(Duration::from_millis));
        let mut time = |secs| told.next().flatten().unwrap_or(Duration::from_secs(secs));
        Rise { within: time(60), serves: time(60), rests: time(30), way: Way::Whole, falls: 0, tries: 0, before_fell: false, next: None, of: None, gone: false, down: None }
    }

    /// How long the next start waits: a Core that keeps falling as soon as it
    /// begins is begun ever more slowly, rather than in a loop that burns a
    /// processor.
    fn delay(&self) -> Duration {
        match self.falls {
            _ if self.way == Way::Last => self.rests,
            0 | 1 => Duration::ZERO,
            n => Duration::from_millis(50 << (n - 2).min(7)).min(Duration::from_secs(5)),
        }
    }
}

/// How far a Core has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    /// It was begun. Whatever it says first says that it serves: one of this
    /// version has nothing to say before, and one of before cannot tell.
    Begun,
    /// It was handed off to. Only `Serves` counts, as what comes before that
    /// may still be of the version before it.
    Follows,
    Serves,
    /// It has served for long enough.
    Up,
}

impl CoreLink {
    pub(super) fn serves(&self) -> bool {
        matches!(self.stage, Stage::Serves | Stage::Up)
    }

    /// Takes note of a message of the Core's: of how far it has come by it.
    pub(super) fn said(&mut self, message: &ToKeeper) {
        let serves = match self.stage {
            Stage::Begun => true,
            Stage::Follows => matches!(message, ToKeeper::Serves),
            Stage::Serves | Stage::Up => false,
        };
        if serves {
            (self.stage, self.since) = (Stage::Serves, Instant::now());
        }
    }
}

/// Whether the computer could not begin one more process just now, which says
/// nothing of the program: no process, no memory or no file is left.
fn passes(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::OutOfMemory) || [sys::EMFILE, sys::ENFILE].map(Some).contains(&e.raw_os_error())
}

impl Keeper {
    /// Starts a Core and tells it everything it needs to rebuild every
    /// screen. Never fails the Keeper: a Core that cannot start is retried.
    pub(super) fn start_core(&mut self) {
        self.rise.next = None;
        if self.core.is_some() {
            return; // the one that was handed over (`watch_all`)
        }
        if self.goes_down() {
            self.refresh_all();
            self.rise.next = Some(Instant::now() + Duration::from_secs(1));
            return;
        }
        let installed = self.program();
        if let Some(of) = installed.as_deref().and_then(handoff::which) {
            if self.rise.of.is_some_and(|before| before != of) {
                // Another program stands there by now.
                (self.rise.way, self.rise.falls, self.rise.tries, self.rise.before_fell) = (Way::Whole, 0, 0, false);
            }
            self.rise.of = Some(of);
        }
        self.ask_the_version_before_again(installed.as_deref());
        let (program, told) = match &self.rise.way {
            Way::Whole => (installed, false),
            Way::Told => (installed, true),
            Way::Before(program) => (Some(program.clone()), false),
            Way::Last => (installed, self.rise.tries % TOLD == TOLD - 1),
        };
        let fell = told.then_some(self.rise.falls);
        let gone = std::mem::replace(&mut self.rise.gone, program.is_none());
        let Some(program) = program else {
            // Nothing fell. It is looked for until there is one again.
            if !gone {
                eprintln!("moonship keeper: its program is not at {} any more, and there is none to start a Core from", self.exe.display());
            }
            self.rise.next = Some(Instant::now() + Duration::from_secs(1));
            return;
        };
        let Err(e) = self.try_start_core(&program, fell) else { return };
        eprintln!("moonship keeper: could not start a Core: {e}");
        if passes(&e) {
            self.rise.next = Some(Instant::now() + Duration::from_secs(1));
        } else {
            self.core_fell(Duration::from_millis(50));
        }
    }

    /// Whether this computer goes down: the Core left because of it, and the next
    /// one would find every program ended and note that. Until then their output
    /// is read on, without which some could not end. A computer that still runs
    /// after so long does not go down.
    fn goes_down(&mut self) -> bool {
        if !crate::down::said() {
            self.rise.down = None;
            return false;
        }
        let since = *self.rise.down.get_or_insert_with(|| {
            eprintln!("moonship keeper: this computer goes down, and no Core is begun any more");
            Instant::now()
        });
        since.elapsed() < GOES_DOWN
    }

    pub(super) fn core_died(&mut self) {
        // Its exit may come before what it wrote last, which a client may
        // have been told is done: that is read and carried out first.
        self.read_core();
        let Some(core) = self.core.take() else { return };
        self.sources.remove(&core.stream.as_raw_fd());
        let up = core.stage == Stage::Up || core.stage == Stage::Serves && core.since.elapsed() >= self.rise.serves;
        drop(core); // closing the socket also removes its kqueue filters
        self.throttled = false;
        // Pauses were asked for the dead Core's watchers, which died with it;
        // the screens it was sending in pieces it never completed.
        for t in self.terminals.values_mut() {
            t.paused = false;
            t.pending = Vec::new();
        }
        if self.stopping {
            return;
        }
        // One that left as this computer goes down did not fall.
        if up || self.goes_down() {
            self.start_core();
        } else {
            self.core_fell(Duration::ZERO);
        }
    }

    /// A Core ended before it had come up, or could not be begun. The next one
    /// waits for `least`, or for as long as it has to.
    fn core_fell(&mut self, least: Duration) {
        self.rise.falls += 1;
        self.rise.tries += 1;
        if self.rise.tries == TRIES {
            self.next_way();
        }
        let delay = self.rise.delay().max(least);
        if delay.is_zero() {
            return self.start_core();
        }
        eprintln!("moonship keeper: the Core fell, {} in a row; the next one starts in {delay:?}", self.rise.falls);
        self.refresh_all(); // with no Core, stop reading until one starts
        self.rise.next = Some(Instant::now() + delay);
    }

    /// Goes another way, as this one was tried often enough.
    fn next_way(&mut self) {
        let (way, said) = match &self.rise.way {
            Way::Whole => (Way::Told, "is told of it".to_owned()),
            Way::Told => {
                // Whoever brings new versions by itself is not to bring this
                // one again.
                let installed = self.program();
                before::keep_fell(&installed.as_deref().and_then(handoff::version_of).unwrap_or_else(|| version!().to_owned()));
                match self.version_before(installed.as_deref()) {
                    Ok(before) => (Way::Before(before.program), format!("is Moonship {}, the version before", before.version)),
                    Err(why) => (Way::Last, format!("is begun after a rest: there is no version before, as {why}")),
                }
            }
            Way::Before(_) => {
                self.rise.before_fell = true;
                (Way::Last, "is of the version that fell, and begun after a rest".to_owned())
            }
            Way::Last => return,
        };
        eprintln!("moonship keeper: {} Cores fell in a row. The next one {said}", self.rise.falls);
        (self.rise.way, self.rise.tries) = (way, 0);
    }

    /// That it could not be begun may have been the computer's doing, which was
    /// too busy for an answer, and then it is the one way that leads on.
    fn ask_the_version_before_again(&mut self, installed: Option<&Path>) {
        if self.rise.way != Way::Last || self.rise.before_fell {
            return;
        }
        if let Ok(before) = self.version_before(installed) {
            eprintln!("moonship keeper: the next Core is Moonship {}, the version before, which can be begun by now", before.version);
            (self.rise.way, self.rise.tries) = (Way::Before(before.program), 0);
        }
    }

    /// The version before the one that is `installed`, where its program still
    /// stands and can go on with what is here.
    fn version_before(&self, installed: Option<&Path>) -> Result<Before, String> {
        let before = installed.and_then(back::set_aside).or_else(before::read).ok_or("none is noted")?;
        if before::file(&before.program) == installed.and_then(before::file) {
            return Err("the one noted is this one".into());
        }
        self.agrees(&before.program).map(|()| before)
    }

    /// Whether `program` would be a Core for what is here, asked as before a
    /// handoff.
    pub(super) fn agrees(&self, program: &Path) -> Result<(), String> {
        let state = handoff::State { next_id: self.next_id, layout: self.layout.clone(), ..handoff::State::default() };
        handoff::check(&self.runtime, program, "core", &state.encode())
    }

    /// Once a second: ends a Core that does not do what it owes, as to come to
    /// serve, and counts from nothing again once one has come up.
    pub(super) fn look_after_core(&mut self) {
        let Some(core) = &self.core else { return };
        // Its end is told, but where it could not be watched.
        if sys::collected(core.pid) {
            return self.core_died();
        }
        // One of before 0.62 does not know how to listen anew.
        let hangs = [((!core.serves()).then_some(core.since), "serve"), (core.closed, "end"), (core.asked, "listen anew")];
        if let Some((_, what)) = hangs.iter().find(|(since, _)| since.is_some_and(|at| at.elapsed() >= self.rise.within)) {
            eprintln!("moonship keeper: the Core does not {what} for {:?}, and is ended", self.rise.within);
            let _ = sys::signal_process(core.pid, sys::SIGKILL);
            // Whatever it waits for, the next one does not wait for it. It is
            // collected once it is gone, as the program of a closed Terminal.
            self.by_pid.insert(core.pid, 0);
            return self.core_died();
        }
        if core.stage == Stage::Serves && core.since.elapsed() >= self.rise.serves {
            self.core_is_up();
        }
    }

    fn core_is_up(&mut self) {
        let Some(core) = &mut self.core else { return };
        core.stage = Stage::Up;
        (self.rise.falls, self.rise.tries) = (0, 0);
        // The version before stays in the place of the one that fell, until
        // another one is there.
        if matches!(self.rise.way, Way::Before(_)) {
            return;
        }
        (self.rise.way, self.rise.before_fell) = (Way::Whole, false);
        if let Ok(Some(fell)) = before::fell()
            && self.program().as_deref().and_then(handoff::version_of).as_deref().and_then(Version::parse).is_some_and(|version| fell <= version)
        {
            before::forget_fell();
        }
    }
}
