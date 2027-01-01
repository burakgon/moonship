//! The App's updates (ADR-0007): a thread asks the feed soon after launch
//! and once a day, fetches what is newer unless the settings say only to
//! tell of it, and installs it when asked. The Sidebar's version button
//! also shows where the update stands.

use crate::update::taken::Taken;
use crate::update::{self, Release, Source, Version};
use super::releases::{self, Preview};
use desktop::window::Waker;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// What Moonship does of itself about what is newer, of its own and of the
/// agents (ADR-0078).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Brings it by itself.
    #[default]
    Download,
    /// Tells that something newer is out, fetched when the user says.
    Check,
    /// Asks only when the user does.
    Off,
}

impl Mode {
    /// As the settings file says it.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Download => "download",
            Mode::Check => "check",
            Mode::Off => "off",
        }
    }

    /// As a computer says it to others, and the settings of its agents: what
    /// is brought by itself is installed, too.
    pub fn word(self) -> &'static str {
        match self {
            Mode::Download => "install",
            other => other.name(),
        }
    }

    pub fn of(word: &str) -> Option<Mode> {
        [Mode::Download, Mode::Check, Mode::Off].into_iter().find(|mode| mode.word() == word)
    }
}

/// Where an update stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stage {
    Quiet,
    /// Looked for, as the user asked.
    Checking,
    /// Out, not fetched: the settings say only to tell of it.
    Available(Version),
    Fetching(Version),
    /// Fetched and checked, ready to take the bundle's place.
    Ready(Version),
    Installing(Version),
    /// In the bundle's place, the Terminals moved to it: the App opens anew.
    Installed(Version),
    /// Already installed by another process. Only reopen on explicit request.
    Replaced(Version),
    /// The user asked, and this is the newest.
    Newest,
    /// A local build without a configured update source.
    Manual,
    /// The user asked or clicked, and it went wrong.
    Failed(String),
}

impl Stage {
    pub(super) fn target(&self) -> Option<Version> {
        match self {
            Self::Available(v) | Self::Fetching(v) | Self::Ready(v) | Self::Installing(v) | Self::Installed(v) | Self::Replaced(v) => Some(*v),
            _ => None,
        }
    }
    /// How the Sidebar names it: a word for the tests, what it shows, and
    /// whether a click does something.
    pub fn shown(&self) -> Option<(&'static str, String, bool)> {
        Some(match self {
            Stage::Quiet => return None,
            Stage::Checking => ("checking", "Checking…".into(), false),
            Stage::Available(version) => ("available", format!("Update {version}"), true),
            Stage::Fetching(version) => ("fetching", format!("Downloading {version}…"), true),
            Stage::Ready(version) => ("ready", format!("Update {version}"), true),
            Stage::Installing(version) => ("installing", format!("Installing {version}…"), false),
            Stage::Installed(_) => ("installed", "Restart to finish".into(), true),
            Stage::Replaced(v) => ("replaced", format!("Restart · {v}"), true),
            Stage::Newest => ("newest", "Up to date".into(), false),
            Stage::Manual => ("manual", "Update by hand".into(), true),
            Stage::Failed(_) => ("failed", "Update failed".into(), true),
        })
    }
}

/// What the user asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Asked {
    Nothing,
    /// Check the local installation without consulting the feed.
    Inspect,
    Restart(Version),
    Check,
    /// Fetch what is out, then install it.
    Update,
    Install,
}

/// How long after launch the first look is: the App's own start comes first.
pub const FIRST: Duration = Duration::from_secs(5);
/// How often the App looks again, as Sparkle does by default.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// And after one that found a version that is too new to come by itself.
const SOON: Duration = Duration::from_secs(60 * 60);
/// How long "Up to date" and "Update failed" show.
const TOLD: Duration = Duration::from_secs(6);

struct State {
    mode: Mode,
    /// Whether this computer's Core brings what is newer by itself: none
    /// while that is not known.
    left: Option<bool>,
    stage: Stage,
    asked: Asked,
    /// What the feed told of last.
    release: Option<Release>,
    /// The app fetched, ready.
    fetched: Option<PathBuf>,
    /// When a stage the user asked for goes.
    until: Option<Instant>,
    /// Where updates come from, once the thread has checked the bundle's
    /// signature: none for a build that updates by hand.
    source: Option<Source>,
    preview: Option<(Version, Preview)>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

/// The window's side of the updates.
pub struct Updater {
    shared: Arc<Shared>,
    bundle: PathBuf,
}

/// The thread's side.
pub struct Worker {
    shared: Arc<Shared>,
    bundle: PathBuf,
    /// How long after launch the first look is.
    first: Duration,
}

fn lock(shared: &Shared) -> MutexGuard<'_, State> {
    shared.state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Updater {
    /// The updates of the running bundle, if it is one; and the thread's
    /// side, to run once the window can be woken. Whether the bundle is
    /// one that updates, which `codesign` takes a while to tell, the thread
    /// finds out: the window opens meanwhile.
    pub fn new(mode: Mode, first: Duration) -> Option<(Updater, Worker)> {
        let bundle = update::running_bundle()?;
        let state = State { mode, left: None, stage: Stage::Quiet, asked: Asked::Nothing, release: None, fetched: None, until: None, source: None, preview: None };
        let shared = Arc::new(Shared { state: Mutex::new(state), changed: Condvar::new() });
        let worker = Worker { shared: shared.clone(), bundle: bundle.clone(), first };
        Some((Updater { shared, bundle }, worker))
    }

    pub fn stage(&self) -> Stage {
        lock(&self.shared).stage.clone()
    }

    pub fn bundle(&self) -> &Path {
        &self.bundle
    }

    pub fn set_mode(&self, mode: Mode) {
        lock(&self.shared).mode = mode;
        self.shared.changed.notify_all();
    }

    /// Whether the Core of this computer brings what is newer by itself:
    /// the App then leaves it to that, but for what the user asks.
    pub fn leave(&self, brings: Option<bool>) {
        let mut state = lock(&self.shared);
        if state.left != brings {
            state.left = brings;
            self.shared.changed.notify_all();
        }
    }

    pub fn inspect(&self) {
        let mut state = lock(&self.shared);
        if state.asked == Asked::Nothing && !matches!(state.stage, Stage::Installing(_) | Stage::Installed(_)) {
            state.asked = Asked::Inspect;
            self.shared.changed.notify_all();
        }
    }

    /// Keep a pending review pinned to its version. In particular, a
    /// second click must not replace the package under an Install button.
    pub fn check_now(&self) {
        let mut state = lock(&self.shared);
        if matches!(state.stage, Stage::Quiet | Stage::Failed(_) | Stage::Newest) {
            state.asked = Asked::Check;
            state.stage = Stage::Checking;
            state.until = None;
            self.shared.changed.notify_all();
        }
    }

    pub fn confirm(&self, reviewed: Version) {
        let mut state = lock(&self.shared);
        if !matches!(state.asked, Asked::Nothing | Asked::Inspect) || state.stage.target() != Some(reviewed) {
            return;
        }
        (state.asked, state.stage) = match state.stage {
            Stage::Ready(_) => (Asked::Install, Stage::Installing(reviewed)),
            Stage::Available(_) => (Asked::Update, Stage::Fetching(reviewed)),
            _ => return,
        };
        self.shared.changed.notify_all();
    }

    /// A restart and an install are separate approvals, even if the
    /// version on the button happened to stay the same.
    pub fn restart(&self, reviewed: Version) {
        let mut state = lock(&self.shared);
        if state.stage == Stage::Replaced(reviewed) && matches!(state.asked, Asked::Nothing | Asked::Inspect) {
            state.asked = Asked::Restart(reviewed);
            self.shared.changed.notify_all();
        }
    }

    /// Only load a preview when the user asks. Keep a single request per
    /// release even if the window closes and reopens while it is loading.
    pub(super) fn preview(&self, version: Version, retry: bool, waker: Waker) -> Preview {
        let mut state = lock(&self.shared);
        if let Some((v, preview)) = &state.preview && *v == version
            && !(retry && matches!(preview, Preview::Unavailable(_))) {
            return preview.clone();
        }
        let Some(source) = state.source.clone() else { return Preview::Unavailable("This build updates by hand.") };
        state.preview = Some((version, Preview::Loading));
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let loaded = releases::preview(version, source.release_notes(version));
            let mut state = lock(&shared);
            if let Some((v, preview)) = &mut state.preview && *v == version && matches!(preview, Preview::Loading) {
                *preview = loaded;
            }
            drop(state);
            waker.wake();
        });
        Preview::Loading
    }

    /// At quit: installs what is ready, here and now, so that the next
    /// launch is of it. Whether it did. It may have been taken back since it
    /// came: so it is asked for once more, and stays for the next time where
    /// nobody answers.
    pub fn install_ready(&self) -> bool {
        let (app, source, expected) = {
            let mut state = lock(&self.shared);
            match (&state.stage, &state.fetched, &state.source) {
                (Stage::Ready(version), Some(app), Some(source)) => {
                    let ready = (app.clone(), source.clone(), *version);
                    state.stage = Stage::Installing(*version);
                    ready
                }
                _ => return false,
            }
        };
        let why = match taken_back(&source, expected) {
            Ok(why) => why,
            Err(why) => Some(format!("Moonship {expected} is installed another time: {why}")),
        };
        if let Some(why) = why {
            eprintln!("moonship: {why}");
            let mut state = lock(&self.shared);
            (state.stage, state.fetched, state.release) = (Stage::Quiet, None, None);
            return false;
        }
        let installed = install(&source, &app, &self.bundle, expected);
        let mut state = lock(&self.shared);
        state.stage = match installed {
            Ok(version) => Stage::Installed(version),
            Err(why) => Stage::Failed(why),
        };
        matches!(state.stage, Stage::Installed(_))
    }
}

/// Whether `expected` was taken back since it came, as a person is told it: its
/// download is removed then. An error where nobody says so within seconds.
fn taken_back(source: &Source, expected: Version) -> Result<Option<String>, String> {
    let newest = update::newest_soon(source)?;
    if newest >= expected {
        return Ok(None);
    }
    let _ = std::fs::remove_dir_all(update::cache().join(expected.to_string()));
    Ok(Some(format!("Moonship {expected} was taken back, and {newest} is the newest: it was not installed.")))
}

/// Installs `app` in the bundle's place, one update at a time. Where the Core
/// does not go on as it, the App does all the same: it asks it again as it
/// opens.
fn install(source: &Source, app: &Path, bundle: &Path, expected: Version) -> Result<Version, String> {
    let cache = update::cache();
    let _lock = update::Lock::take(&cache)?;
    match update::install(source, app, bundle, expected)? {
        Taken::Waits(why) => eprintln!("moonship: {}", update::taken::says_it_waits(expected, &why)),
        Taken::Fell => return Err(update::back::says_it_fell(expected)),
        _ => {}
    }
    let _ = std::fs::remove_dir_all(cache.join(expected.to_string()));
    Ok(expected)
}

impl Worker {
    /// Looks, fetches and installs as asked, if the bundle is one that
    /// updates; else ends at once.
    pub fn run(self, waker: &Waker) {
        let tell = |stage: Stage| {
            let mut state = lock(&self.shared);
            state.until = matches!(stage, Stage::Manual | Stage::Newest | Stage::Failed(_)).then(|| Instant::now() + TOLD);
            state.stage = stage;
            drop(state);
            waker.wake();
        };
        let mut next = Instant::now() + self.first;
        let Some(source) = Source::of(&self.bundle, None) else {
            // A build that updates by hand says so when asked.
            loop {
                if self.wait(&mut next, waker) == Asked::Check {
                    tell(Stage::Manual);
                }
            }
        };
        lock(&self.shared).source = Some(source.clone());
        loop {
            let asked = self.wait(&mut next, waker);
            // A focus notification queued during a download must not
            // turn our own successful install into an external one.
            if matches!(lock(&self.shared).stage, Stage::Installed(_)) {
                return;
            }
            if let Some(version) = source.replacement(&self.bundle) {
                if asked == Asked::Restart(version) {
                    tell(Stage::Installed(version));
                    return;
                }
                // Supersede a pending offer and its buttons as one change.
                // The offline text is subject to the same checks as a preview.
                let local = releases::preview(version, source.replacement_notes(&self.bundle));
                let mut state = lock(&self.shared);
                if !matches!(state.stage, Stage::Replaced(v) if v == version) {
                    state.release = None;
                    state.fetched = None;
                    state.preview = Some((version, local));
                    state.stage = Stage::Replaced(version);
                    state.until = None;
                    drop(state);
                    waker.wake();
                }
                continue;
            }
            if matches!(asked, Asked::Restart(_)) || matches!(lock(&self.shared).stage, Stage::Replaced(_)) {
                tell(Stage::Failed("The installed copy changed again. Check it before restarting.".into()));
                continue;
            }
            let manual = asked != Asked::Nothing;
            match asked {
                Asked::Inspect | Asked::Restart(_) => continue,
                Asked::Install => self.install(&source, &tell),
                Asked::Update => {
                    if self.fetch(&source, &tell, true) {
                        self.install(&source, &tell);
                    }
                }
                Asked::Check | Asked::Nothing => {
                    if manual {
                        // A check just after launch already answers the
                        // first scheduled query. Do not fetch it twice.
                        next = Instant::now() + DAY;
                        tell(Stage::Checking);
                    }
                    match update::check(&source) {
                        Ok(None) if manual => tell(Stage::Newest),
                        Ok(None) => {}
                        Ok(Some(release)) => {
                            let version = release.version;
                            let mode = {
                                let mut state = lock(&self.shared);
                                state.release = Some(release);
                                state.mode
                            };
                            // One that could not start here comes again
                            // only where a person asks for it.
                            if mode == Mode::Check || !manual && !crate::before::may_come(version) {
                                tell(Stage::Available(version));
                            } else if !manual && let Err(why) = update::comes_by_itself(version) {
                                eprintln!("moonship: {why}");
                                next = Instant::now() + SOON;
                            } else {
                                self.fetch(&source, &tell, manual);
                            }
                        }
                        Err(why) if manual => tell(Stage::Failed(why)),
                        Err(why) => eprintln!("moonship: cannot look for updates: {why}"),
                    }
                }
            }
        }
    }

    /// Waits for what the user asks, or the next look of its own, which it
    /// skips with the settings off or an update already in hand; clears
    /// what was told for a while once that while is over.
    fn wait(&self, next: &mut Instant, waker: &Waker) -> Asked {
        let mut state = lock(&self.shared);
        loop {
            if state.asked != Asked::Nothing {
                return std::mem::replace(&mut state.asked, Asked::Nothing);
            }
            let now = Instant::now();
            if state.until.is_some_and(|until| now >= until) {
                (state.until, state.stage) = (None, Stage::Quiet);
                drop(state);
                waker.wake();
                state = lock(&self.shared);
                continue;
            }
            if now >= *next {
                *next = now + DAY;
                let busy = !matches!(state.stage, Stage::Quiet | Stage::Newest | Stage::Failed(_));
                let left = state.mode == Mode::Download && state.left == Some(true);
                if state.mode != Mode::Off && !busy && !left {
                    return Asked::Nothing;
                }
            }
            let due = state.until.map_or(*next, |until| until.min(*next));
            state = self.shared.changed.wait_timeout(state, due.saturating_duration_since(now)).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Fetches what the feed told of: whether it is ready.
    fn fetch(&self, source: &Source, tell: &impl Fn(Stage), manual: bool) -> bool {
        let Some(release) = lock(&self.shared).release.clone() else { return false };
        tell(Stage::Fetching(release.version));
        let cache = update::cache();
        let fetched = update::Lock::take(&cache).and_then(|_lock| update::fetch(source, &release, &cache, &self.bundle));
        match fetched {
            Ok(app) => {
                lock(&self.shared).fetched = Some(app);
                tell(Stage::Ready(release.version));
                true
            }
            Err(why) => {
                eprintln!("moonship: cannot fetch Moonship {}: {why}", release.version);
                let reviewing = lock(&self.shared).preview.as_ref().is_some_and(|(v,_)| *v == release.version);
                tell(if manual || reviewing { Stage::Failed(why) } else { Stage::Quiet });
                false
            }
        }
    }

    fn install(&self, source: &Source, tell: &impl Fn(Stage)) {
        let fetched = {
            let state = lock(&self.shared);
            state.fetched.clone().zip(state.release.as_ref().map(|release| release.version))
        };
        let Some((app, version)) = fetched else { return };
        tell(Stage::Installing(version));
        // An App stands open for days with what it offers. Where nobody answers
        // it is installed as asked.
        let installed = match taken_back(source, version) {
            Ok(Some(why)) => Err(why),
            _ => install(source, &app, &self.bundle, version),
        };
        match installed {
            Ok(version) => tell(Stage::Installed(version)),
            Err(why) => {
                eprintln!("moonship: cannot install Moonship {version}: {why}");
                tell(Stage::Failed(why));
            }
        }
    }
}
