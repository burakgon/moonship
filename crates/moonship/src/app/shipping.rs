//! The panel's Changes: what is different in the workspace in front, how far
//! its branch got, and one button that names the next step. Each workspace
//! keeps what was read and what was typed for it as long as the window is
//! open, so that coming back to one shows it at once.
mod clock;
mod form;
mod onward;
mod scene;
mod state;
mod switch;
#[cfg(test)]
mod tests;
use super::{changes::{Shown, Told}, connection::Connection, pull_request::{Draft, Way}, menus::Command, multiline::Editor, projects::request, sidebar::Rect, text_field::visible, theme::Theme};
use crate::{projects, review};
pub use clock::Pulse;
use clock::{Clock, Look, Sight};
use desktop::window::{self, Event, Key, KeyKind, Mouse, MouseKind, Pointer, View, modifiers};
use form::Form;
use scene::{Action, Scene, capital};
use crate::app::projects::{array as projects_array, read as projects_read};
pub use scene::Look as Seeing;
pub use state::{Pull, Step, age};
use state::{Checks, Place, Plan, Preview, Seen, Standing, State};
use onward::{Branches, Fetched};
pub use switch::{Switcher, Switched};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How many workspaces are kept beside the one in front.
const KEPT: usize = 32;
const LOST: &str = "The connection broke off. Refresh to see where this stands.";
/// How long nothing is said while the first look is taken.
const PATIENCE: Duration = Duration::from_millis(300);

/// The workspace in front, as the window knows it.
pub struct Front {
    pub connection: Connection,
    pub id: String,
    /// Where a computer from before 0.17 is asked: a Terminal, and the
    /// folder it works in.
    pub terminal: u32,
    pub folder: String,
    /// It can be deleted. A project's own folder stays.
    pub leaves: bool,
    pub pulse: Pulse,
    pub panel: bool,
    pub active: bool,
}

struct Answer {
    state: State,
    /// Its computer does not know the question.
    older: bool,
}

type Reading = mpsc::Receiver<Result<Answer, String>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doing {
    Commit,
    Push,
    Amend,
    Pull,
    Update,
    Rebase,
    Continue,
    Abort,
    Replace,
    Discard,
    Restore,
    Switch,
    /// The branches to switch to are read.
    Branches,
    /// One file of a conflict is settled.
    Settle,
    Unsettle,
    /// What a question is about is read before it is asked.
    Reading,
    /// The repository's own settings that run programs are allowed.
    Allow,
    Disallow,
}

impl Doing {
    /// What the button says meanwhile.
    fn says(self) -> &'static str {
        match self {
            Self::Commit => "Committing…",
            Self::Push | Self::Replace => "Pushing…",
            Self::Amend => "Amending…",
            Self::Pull => "Pulling…",
            Self::Update => "Updating…",
            Self::Rebase => "Rebasing…",
            Self::Continue => "Continuing…",
            Self::Abort => "Aborting…",
            Self::Discard => "Discarding…",
            Self::Restore => "Bringing back…",
            Self::Switch => "Switching…",
            Self::Branches => "Reading branches…",
            Self::Settle => "Resolving…",
            Self::Unsettle => "Putting it back…",
            Self::Reading => "Reading…",
            Self::Allow => "Allowing…",
            Self::Disallow => "Stopping…",
        }
    }
}

enum Done {
    /// And where the workspace stands now, if that came along.
    Made(Option<Box<State>>),
    /// The same, with what its computer said of it.
    Said(String, Option<Box<State>>),
    Preview(Preview),
    /// A push that runs hooks tells so first.
    Plan(Plan),
    Failed(String),
    /// A hook refused it: why, and what the hook said.
    Refused(String, String),
    /// What a discard kept, by its stash commit and name, and how many files.
    Discarded { stash: String, label: String, count: usize, state: Option<Box<State>> },
    Branches(Branches),
    /// A question, with the key of what it shows.
    Ask(Box<Asking>),
}

/// What a discard kept, as long as it can be brought back from here.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Undo {
    stash: String,
    label: String,
    count: usize,
}

/// How often the branch's remote is looked at: soon after the window comes
/// back, and else now and then while the panel is in sight.
const FETCH_SOON: Duration = Duration::from_secs(60);
const FETCH_EVERY: Duration = Duration::from_secs(300);
/// The longest pause between looks at a remote that could not be reached.
const FETCH_AGAIN_MOST: Duration = Duration::from_secs(900);
/// Looks in a row that did not reach the remote before the panel says so.
const FETCH_LASTS: u32 = 4;
/// The seconds a look at the remote has first, and at most.
const FETCH_LIMIT: u64 = 30;
const FETCH_MOST: u64 = 180;

struct Job {
    what: Option<Doing>,
    answer: mpsc::Receiver<Done>,
}

struct Work {
    connection: Connection,
    id: String,
    leaves: bool,
    /// The last answer without GitHub, and the last look there.
    here: Option<State>,
    seen: Option<Seen>,
    /// Both together: what the panel shows.
    state: Option<State>,
    /// Why there is nothing to show, or what GitHub could not tell.
    unread: Option<String>,
    guidance: String,
    /// What went wrong, as long as the branch is where it was then.
    trouble: Option<(String, Place)>,
    older: bool,
    /// How often the files were read.
    looks: u64,
    /// Where the branch was when GitHub was asked last.
    asked: Option<Place>,
    /// Its computer could not be reached.
    lost: bool,
    /// When it came to the front first, and whether the window has said
    /// that this takes long.
    since: Instant,
    slow: bool,
    clock: Clock,
    readings: [Option<Reading>; 2],
    job: Option<Job>,
    form: Option<Form>,
    draft: Option<Editor>,
    plan: Option<Plan>,
    /// What was written for a pull request that is not open yet.
    request: Option<Draft>,
    scroll: f64,
    /// What its computer said of the last step, as long as the branch is
    /// where that left it, and what a refusing hook said.
    notice: Option<(String, Option<Place>)>,
    refused: Option<String>,
    undo: Option<Undo>,
    /// When its remote was looked at last, the look on its way, whether one
    /// is due soon, and whether its computer cannot look at all.
    fetched: Option<Instant>,
    fetching: Option<mpsc::Receiver<Fetched>>,
    fetch_soon: bool,
    fetch_never: bool,
    /// The person asked for the look at the remote: what came of it is said.
    fetch_asked: bool,
    /// How long a look may take: more after one that took longer.
    fetch_limit: u64,
    /// A look the remote did not answer stops the looks by themselves, until
    /// one the person asked for goes through.
    fetch_stopped: bool,
    /// Looks in a row that ran out of time.
    fetch_slow: u8,
    /// Looks in a row that did not reach the remote: the next waits longer.
    fetch_missed: u32,
    /// A question that came, for the window to ask.
    question: Option<Asking>,
    /// The branches read for a switch, for the window to show.
    branches: Option<Branches>,
}

impl Work {
    fn new(front: &Front) -> Self {
        Self {
            connection: front.connection.clone(),
            id: front.id.clone(),
            leaves: front.leaves,
            here: None,
            seen: None,
            state: None,
            unread: None,
            guidance: String::new(),
            trouble: None,
            older: false,
            looks: 0,
            asked: None,
            lost: false,
            since: Instant::now(),
            slow: false,
            clock: Clock::default(),
            readings: [None, None],
            job: None,
            form: None,
            draft: None,
            plan: None,
            request: None,
            scroll: 0.,
            notice: None,
            refused: None,
            undo: None,
            fetched: None,
            fetching: None,
            fetch_soon: true,
            fetch_never: false,
            fetch_asked: false,
            fetch_limit: FETCH_LIMIT,
            fetch_stopped: false,
            fetch_slow: 0,
            fetch_missed: 0,
            question: None,
            branches: None,
        }
    }

    fn is(&self, front: &Front) -> bool {
        self.connection.same(&front.connection) && self.id == front.id
    }

    fn doing(&self) -> Option<Doing> {
        self.job.as_ref().and_then(|job| job.what)
    }

    fn looking(&self, look: Look) -> bool {
        self.readings[look as usize].is_some()
    }

    fn take(&mut self, look: Look, answer: Result<Answer, String>) {
        match (look, answer) {
            (Look::Here, Ok(answer)) => {
                (self.here, self.older, self.unread) = (Some(answer.state), answer.older, None);
                self.looks += 1;
            }
            (Look::Here, Err(reason)) => self.unread = Some(reason),
            (Look::There, Ok(Answer { state, .. })) => {
                self.guidance = if state.checked { String::new() } else { state.reason.clone() };
                // What it told before is still the best there is.
                if state.checked {
                    self.seen = Some(Seen { state, place: None });
                }
            }
            // The branch moved under it: look once more.
            (Look::There, Err(reason)) if reason == projects::CHANGED => self.clock.again(Look::There),
            (Look::There, Err(reason)) => self.guidance = reason,
        }
        self.settle();
    }

    /// Puts the two answers together.
    fn settle(&mut self) {
        let Some(here) = &self.here else { return };
        if let Some(seen) = &mut self.seen
            && seen.place.is_none()
            && seen.state.head == here.head
        {
            seen.place = Some(here.place());
        }
        let mut state = self.seen.as_ref().map_or_else(|| here.clone(), |seen| here.with(seen));
        if state.reason.is_empty() {
            state.reason.clone_from(&self.guidance);
        }
        if self.trouble.as_ref().is_some_and(|(_, place)| *place != here.place()) {
            (self.trouble, self.refused) = (None, None);
        }
        match &mut self.notice {
            Some((_, place @ None)) => *place = Some(here.place()),
            Some((_, Some(place))) if *place != here.place() => self.notice = None,
            _ => {}
        }
        // Pushed, by whomever: what comes next is for GitHub to say.
        if here.open_question(self.seen.as_ref()) && self.asked.as_ref() != Some(&here.place()) {
            self.clock.again(Look::There);
        }
        // Merged, the project's own folder is no more to delete than before.
        if !self.leaves && state.next == Some(Step::Delete) {
            state.next = None;
        }
        // Nothing to commit any more: the form has nothing to offer.
        if state.files.is_empty() && self.doing().is_none() {
            self.put_away();
        }
        self.state = Some(state);
    }

    /// Puts the form away. What was written stays for the next time.
    fn put_away(&mut self) {
        if let Some(form) = self.form.take() {
            self.draft = form.draft();
            self.job = None;
        }
    }

    fn fail(&mut self, reason: String) {
        self.notice = None;
        match (&mut self.form, &self.here) {
            (Some(form), _) => form.problem = Some(reason),
            (None, Some(here)) => self.trouble = Some((reason, here.place())),
            (None, None) => self.unread = Some(reason),
        }
    }

    /// A hook refused: why, and what it said, for the agent.
    fn refuse(&mut self, reason: String, said: String) {
        self.fail(reason);
        match &mut self.form {
            Some(form) => form.refused = Some(said),
            None => self.refused = Some(said),
        }
    }

    /// Whether to look at its remote now: never while anything else is
    /// done with it, and never for a computer that cannot.
    fn fetch_due(&self, now: Instant) -> bool {
        let Some(state) = &self.state else { return false };
        let since = self.fetched.map_or(Duration::MAX, |at| now.duration_since(at));
        let due = self.fetch_soon && since >= FETCH_SOON || since >= self.fetch_every();
        due && state.onward && state.git && !state.remote.is_empty() && state.paused.is_none() && !self.fetch_never && !self.fetch_stopped
            && self.fetching.is_none() && self.job.is_none() && self.question.is_none()
    }

    /// How long the looks by themselves wait: more after each one that did
    /// not reach the remote, from a minute to a quarter of an hour.
    fn fetch_every(&self) -> Duration {
        match self.fetch_missed {
            0 => FETCH_EVERY,
            missed => FETCH_SOON.saturating_mul(1 << (missed - 1).min(8)).min(FETCH_AGAIN_MOST),
        }
    }

    /// What came of a look at its remote, `None` where the answer was lost,
    /// and what the panel says of it: all of it where the person asked for
    /// it, and of a look by itself only that the looks stop.
    fn looked(&mut self, answer: Option<Fetched>, asked: bool) -> Option<String> {
        let remote = self.state.as_ref().map(|state| visible(&state.remote)).unwrap_or_default();
        let stopped = format!("Moonship stops looking at {remote} by itself until Fetch from {remote} goes through.");
        if !matches!(answer, Some(Fetched::Slow)) {
            self.fetch_slow = 0;
        }
        if !matches!(answer, Some(Fetched::Offline) | None) {
            self.fetch_missed = 0;
        }
        match answer {
            // What it saw is read as soon as nothing else is done.
            Some(Fetched::Looked) => {
                (self.fetch_never, self.fetch_stopped) = (false, false);
                self.clock.again(Look::Here);
                asked.then(|| format!("Fetched from {remote}."))
            }
            // No network, or a server that is down, can pass, as can an
            // answer that was lost: it is looked at again by itself after a
            // pause that grows, and said only where it lasts, once, or where
            // the person asked.
            Some(Fetched::Offline) | None => {
                self.fetch_missed = self.fetch_missed.saturating_add(1);
                if asked {
                    Some(format!("{remote} could not be reached. Moonship looks again in a while."))
                } else {
                    (self.fetch_missed == FETCH_LASTS)
                        .then(|| format!("{remote} could not be reached for a while: it may have commits the panel does not count yet. Moonship keeps looking."))
                }
            }
            Some(Fetched::Never) => {
                self.fetch_never = true;
                asked.then(|| UPDATE.to_owned())
            }
            // A large first look is given twice the time the next time. A
            // second look in a row that runs out of time, or one that had
            // the most time, stops the looks: a key that waits for a touch
            // or an approval is not asked for again and again.
            Some(Fetched::Slow) => {
                let given = self.fetch_limit;
                self.fetch_limit = (given * 2).min(FETCH_MOST);
                self.fetch_slow = self.fetch_slow.saturating_add(1);
                let stops = !self.fetch_stopped && (self.fetch_slow >= 2 || given >= FETCH_MOST);
                self.fetch_stopped |= stops;
                if stops {
                    Some(format!("{remote} did not answer in time. {stopped}"))
                } else if asked && self.fetch_limit > given {
                    Some(format!("{remote} took longer to answer than it was given. The next look waits longer."))
                } else {
                    asked.then(|| format!("{remote} did not answer in time."))
                }
            }
            Some(Fetched::Refused) => {
                let first = !std::mem::replace(&mut self.fetch_stopped, true);
                (asked || first).then(|| format!("{remote} did not answer without a password or a prompt. {stopped}"))
            }
            // The repository's own settings, or what else its computer
            // said: the same each time, so it is not asked again by itself.
            Some(Fetched::Failed(reason)) => {
                let first = !std::mem::replace(&mut self.fetch_stopped, true);
                (asked || first).then(|| format!("{reason} {stopped}"))
            }
        }
    }

    /// Whether its remote can be looked at by hand now.
    fn fetchable(&self) -> bool {
        self.state.as_ref().is_some_and(|state| state.onward && state.git && !state.remote.is_empty() && state.paused.is_none())
            && self.fetching.is_none()
            && self.doing().is_none()
    }

    fn fetch(&mut self, view: View, now: Instant) {
        let (tx, answer) = mpsc::channel();
        let (connection, id, waker, limit) = (self.connection.clone(), self.id.clone(), view.waker(), self.fetch_limit);
        let looking = std::thread::Builder::new().name("shipping".into()).spawn(move || {
            if tx.send(onward::fetch(&connection, &id, limit)).is_ok() {
                waker.wake();
            }
        });
        if looking.is_ok() {
            (self.fetching, self.fetched, self.fetch_soon) = (Some(answer), Some(now), false);
        }
    }

    /// Whether the button only says that GitHub is asked.
    fn wondering(&self) -> bool {
        self.looking(Look::There) && self.here.as_ref().is_some_and(|here| here.open_question(self.seen.as_ref())) && self.next().is_none()
    }

    fn next(&self) -> Option<Step> {
        self.state.as_ref().and_then(|state| state.next)
    }

    fn pull(&self) -> Option<&Pull> {
        self.state.as_ref().and_then(|state| state.pull.as_ref())
    }

    fn offline(&self) -> bool {
        self.connection.stale() || self.connection.retired()
    }

    /// What is said while its computer cannot be reached.
    fn away(&self) -> Option<String> {
        let name = if self.connection.remote() { self.connection.name() } else { "This computer" };
        self.offline().then(|| format!("{name} is offline"))
    }

    fn read(&mut self, view: View, look: Look, front: &Front, now: Instant) {
        self.clock.asked(look, now);
        if look == Look::There {
            self.asked = self.here.as_ref().map(State::place);
        }
        let (tx, answer) = mpsc::channel();
        let (connection, id, waker) = (self.connection.clone(), self.id.clone(), view.waker());
        let (terminal, folder) = (front.terminal, front.folder.clone());
        // The id of an older computer's workspace is this window's own.
        let before = self.older || !projects::valid_id(&id);
        let reading = std::thread::Builder::new().name("shipping".into()).spawn(move || {
            let told = if before { Err(projects::UNKNOWN.into()) } else { ask(&connection, &id, look) };
            let answer = match told {
                Ok(state) => Ok(Answer { state, older: false }),
                Err(reason) if reason == projects::UNKNOWN => ask_older(&connection, terminal, &folder).map(|state| Answer { state, older: true }),
                Err(reason) => Err(reason),
            };
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        self.readings[look as usize] = reading.is_ok().then_some(answer);
    }

    /// Does something with this workspace beside the window.
    fn run(&mut self, view: View, what: Option<Doing>, work: impl FnOnce(&Connection, &str) -> Done + Send + 'static) {
        let (tx, answer) = mpsc::channel();
        let (connection, id, waker) = (self.connection.clone(), self.id.clone(), view.waker());
        let running = std::thread::Builder::new().name("shipping".into()).spawn(move || {
            if tx.send(work(&connection, &id)).is_ok() {
                waker.wake();
            }
        });
        match running {
            Ok(_) => self.job = Some(Job { what, answer }),
            Err(_) => self.fail("This computer has no room for another task right now.".into()),
        }
    }

    /// Asks what a commit would be made of, for the form.
    fn preview(&mut self, view: View, amend: bool) {
        let verb = if amend { "amend" } else { "commit" };
        self.run(view, None, move |connection, id| match request(connection, &[verb, id]).map(|body| Preview::parse(&body)) {
            Ok(Some(preview)) => Done::Preview(preview),
            Ok(None) => Done::Failed(UPDATE.into()),
            Err(reason) => Done::Failed(reason),
        });
    }

    /// What there is to see of it, as far as reading changes that.
    fn seen(&self, now: Instant) -> (Option<State>, Option<String>, bool, bool) {
        (self.state.clone(), self.unread.clone(), self.wondering(), self.late(now))
    }

    /// Whether the first look takes so long that this is worth a word.
    fn late(&self, now: Instant) -> bool {
        self.state.is_none() && self.unread.is_none() && now.duration_since(self.since) >= PATIENCE
    }

    /// Takes what came in from the workers: whether there is something else
    /// to show.
    fn poll(&mut self, now: Instant) -> bool {
        let mut came = false;
        for look in [Look::Here, Look::There] {
            let Some(reading) = &self.readings[look as usize] else { continue };
            let answer = match reading.try_recv() {
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(_) => Err(LOST.into()),
                Ok(answer) => answer,
            };
            let before = self.seen(now);
            self.readings[look as usize] = None;
            self.take(look, answer);
            let after = self.seen(now);
            self.clock.answered(look, now, after.0 != before.0);
            came |= after != before;
        }
        if let Some(fetching) = &self.fetching {
            match fetching.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                answer => {
                    self.fetching = None;
                    let asked = std::mem::take(&mut self.fetch_asked);
                    if let Some(words) = self.looked(answer.ok(), asked) {
                        self.notice = Some((words, None));
                        came = true;
                    }
                }
            }
        }
        let Some(job) = &self.job else { return came };
        let done = match job.answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return came,
            Err(_) => Done::Failed(LOST.into()),
            Ok(done) => done,
        };
        let what = self.job.take().and_then(|job| job.what);
        match done {
            Done::Preview(preview) => {
                if let Some(form) = &mut self.form {
                    form.take(preview);
                }
            }
            Done::Plan(plan) => self.plan = Some(plan),
            Done::Made(state) => self.made(state, None, what),
            Done::Said(words, state) => self.made(state, Some(words), what),
            Done::Discarded { stash, label, count, state } => {
                self.made(state, None, what);
                self.undo = Some(Undo { stash, label, count });
            }
            Done::Branches(branches) => self.branches = Some(branches),
            Done::Ask(asking) => self.question = Some(*asking),
            Done::Failed(reason) => {
                self.plan = None;
                self.fail(reason);
                self.clock.again(Look::Here);
            }
            Done::Refused(reason, said) => {
                self.plan = None;
                self.refuse(reason, said);
                self.clock.again(Look::Here);
            }
        }
        true
    }

    /// A step went through: the form goes, and what it left is shown.
    fn made(&mut self, state: Option<Box<State>>, words: Option<String>, what: Option<Doing>) {
        (self.form, self.draft, self.plan, self.trouble, self.refused) = (None, None, None, None, None);
        self.scroll = 0.;
        self.notice = words.map(|words| (words, None));
        match state {
            Some(state) => self.take(Look::Here, Ok(Answer { state: *state, older: false })),
            None => self.clock.again(Look::Here),
        }
        // What was pushed is what GitHub has something new to say about.
        if matches!(what, Some(Doing::Push | Doing::Replace | Doing::Commit | Doing::Switch)) {
            self.clock.again(Look::There);
        }
    }

    fn checks_run(&self) -> bool {
        self.pull().is_some_and(|pull| pull.checks == Checks::Running && matches!(pull.state, Standing::Open | Standing::Draft))
    }

    /// Whether an arc turns in what the panel shows of it.
    fn turns(&self) -> bool {
        self.doing().is_some() || self.wondering() || self.checks_run()
    }
}

const UPDATE: &str = "Update Moonship on this computer to see its changes.";

fn ask(connection: &Connection, id: &str, look: Look) -> Result<State, String> {
    let args = ["ship", id, "--refresh"];
    let body = request(connection, if look == Look::There { &args } else { &args[..2] })?;
    State::parse(&body, id).ok_or_else(|| UPDATE.into())
}

fn ask_older(connection: &Connection, terminal: u32, folder: &str) -> Result<State, String> {
    let stream = connection.stream(false).map_err(|_| "Cannot reach this computer.")?;
    match review::run(stream, connection.remote(), review::Call::list(terminal, folder)) {
        Ok(review::Answer::Files(list)) => Ok(State::older(&list)),
        Err(review::NOT_REPO) => Ok(State::without_git()),
        Ok(_) => Err(LOST.into()),
        Err(reason) => Err(reason.into()),
    }
}

/// What was done, and where that leaves the workspace: one step follows the
/// other in the same moment.
fn made(connection: &Connection, id: &str) -> Done {
    Done::Made(ask(connection, id, Look::Here).ok().map(Box::new))
}

/// Commits what the form says. `place` is the branch and the commit it was
/// written for. A key is refused as soon as the index is another one, as it
/// is when an agent stages a file. Files that are named do not depend on
/// that: they are asked for once more if only the index moved.
#[allow(clippy::too_many_arguments)]
fn commit(connection: &Connection, id: &str, key: Option<String>, place: &(String, String), message: &str, files: &[String], amend: bool, push_too: bool) -> Done {
    let verb = if amend { "amend" } else { "commit" };
    let confirm = |key: &str| {
        let mut args = vec![verb, id, key, message];
        // An amend names its files always: none is its message alone.
        if !files.is_empty() || amend {
            args.push("--");
            args.extend(files.iter().map(String::as_str));
        }
        request(connection, &args)
    };
    let then = |connection: &Connection| {
        if !push_too {
            return made(connection, id);
        }
        match push(connection, id, None) {
            Done::Failed(reason) => Done::Failed(format!("Committed. The push did not go: {reason}")),
            done => done,
        }
    };
    let refused = match key.as_deref().map(confirm) {
        Some(Ok(_)) => return then(connection),
        Some(Err(reason)) if reason == crate::review::ship::REFUSED => return onward::failed(connection, id, reason),
        Some(Err(reason)) => Some(reason),
        None => None,
    };
    let preview = match request(connection, &[verb, id]).map(|body| Preview::parse(&body)) {
        Ok(Some(preview)) => preview,
        Ok(None) => return Done::Failed(refused.unwrap_or_else(|| UPDATE.into())),
        Err(reason) => return Done::Failed(refused.unwrap_or(reason)),
    };
    let same = preview.branch == place.0 && preview.head == place.1;
    if let Some(reason) = refused.filter(|_| !same || files.is_empty() || Some(&preview.key) == key.as_ref()) {
        return Done::Failed(reason);
    }
    if !same {
        return Done::Failed(projects::CHANGED.into());
    }
    match confirm(&preview.key) {
        Ok(_) => then(connection),
        Err(reason) => onward::failed(connection, id, reason),
    }
}

/// Pushes at once, unless something runs with it that a person wants to
/// know of first. Then the key of that plan comes back with the yes.
fn push(connection: &Connection, id: &str, key: Option<String>) -> Done {
    let key = match key {
        Some(key) => key,
        None => match request(connection, &["push", id]).map(|body| Plan::parse(&body)) {
            Ok(Some(plan)) if plan.hooks => return Done::Plan(plan),
            Ok(Some(plan)) => plan.key,
            Ok(None) => return Done::Failed(UPDATE.into()),
            Err(reason) => return Done::Failed(reason),
        },
    };
    match request(connection, &["push", id, &key]) {
        Ok(_) => made(connection, id),
        Err(reason) => onward::failed(connection, id, reason),
    }
}

/// What the window does with a press.
pub enum Outcome {
    Stay,
    /// The diff of a changed file, of a commit or of all of the branch, with
    /// what that is called.
    Show(Shown, String),
    /// The card for a pull request.
    Open,
    Delete,
    /// Under the button: the other steps, with what each is called.
    Menu(Vec<(Step, String)>, Rect),
    /// On a file, and whether that is gone.
    About(String, bool),
    /// The ways to settle a file in conflict, under the button of its row.
    Resolve(String, Rect),
    /// The Moonship on its computer, to this window's.
    Update,
    /// The page of the workspace's pull request: its number and address.
    Page(u64, String),
    /// The agent is to write the message, or to stop.
    Write,
    /// A question before a step that throws away or rewrites.
    Ask(Asking),
    /// Words for the agent of the workspace.
    Hand(String),
    /// A file of its computer, shown where this computer shows files.
    Reveal(String),
}

/// A row of the list of what a diff can be of.
pub struct Source {
    pub title: String,
    /// None is what is not committed.
    pub shown: Option<Shown>,
    /// What the review calls it.
    pub name: String,
    /// The heading it is under.
    pub heading: Option<&'static str>,
}

/// What the window asks before a step, of the workspace it was asked for.
pub struct Asking {
    pub connection: Connection,
    pub id: String,
    pub what: Asked,
    pub title: String,
    /// Each line, and whether it tells of something that is lost.
    pub lines: Vec<(bool, String)>,
    /// Commands as they are typed, each line whole, in a block that
    /// scrolls under the lines.
    pub block: Vec<String>,
    pub accept: String,
    /// A box to tick, and what it does.
    pub check: Option<String>,
    /// The key of the preview the question was built from: the yes is to
    /// what it showed, and to nothing that came since.
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// These files, as the panel listed them.
    Discard(Vec<String>),
    Abort,
    Continue,
    Rebase,
    /// Where the remote branch was when the question was built.
    Replace { lease: String },
    /// To a branch: one there is, or a new one.
    Switch { to: String, new: bool },
    /// One file of a conflict: `ours`, `theirs`, `keep` or `delete`.
    Settle { path: String, how: &'static str },
}

/// What the strip says of a workspace whose panel is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pill {
    Lines(usize, usize),
    Files(usize),
    /// Git waits in the middle of an operation: the files still in
    /// conflict, and what it does, as "Merging".
    Held(usize, &'static str),
}

#[derive(Default)]
pub struct Shipping {
    /// The one in front comes first, if there is one.
    works: Vec<Work>,
    front: bool,
    /// Whether keys go to the message.
    keys: bool,
    hover: Option<Action>,
    held: Option<Action>,
    /// When the next wake was asked for.
    alarm: Option<Instant>,
    /// Whether the window had the keys at the last look.
    active: bool,
    /// The list of branches to switch to, while it is open.
    switcher: Option<Switcher>,
    /// A question of the panel is open in the window: nothing is fetched
    /// under it.
    asking: bool,
}

impl Shipping {
    fn work(&self) -> Option<&Work> {
        self.works.first().filter(|_| self.front)
    }

    fn work_mut(&mut self) -> Option<&mut Work> {
        self.works.first_mut().filter(|_| self.front)
    }

    /// Follows the workspace in front: takes what came in, and asks for
    /// what is due. Whether there is something else to show.
    pub fn tend(&mut self, view: View, front: Option<Front>, now: Instant) -> bool {
        let mut changed = false;
        for (at, work) in self.works.iter_mut().enumerate() {
            changed |= work.poll(now) && at == 0;
        }
        // The branches came: the list to switch to opens with them.
        if let Some(work) = self.works.first_mut().filter(|_| self.front)
            && let Some(branches) = work.branches.take()
        {
            let base = work.state.as_ref().map(|state| state.base.clone()).unwrap_or_default();
            self.switcher = Some(Switcher::new(work.connection.clone(), work.id.clone(), branches, work.clock.working(), base));
            changed = true;
        }
        self.works.retain(|work| !work.connection.retired());
        self.alarm = self.alarm.filter(|at| *at > now);
        let Some(front) = front else {
            if std::mem::take(&mut self.front) && let Some(work) = self.works.first_mut() {
                work.clock.leave();
                changed = true;
            }
            return changed;
        };
        let here = self.work().is_some_and(|work| work.is(&front));
        if !here {
            if let Some(work) = self.work_mut() {
                work.clock.leave();
                // A question not asked yet is of a workspace left: it would
                // come up out of place later.
                work.question = None;
            }
            let work = match self.works.iter().position(|work| work.is(&front)) {
                Some(at) => self.works.remove(at),
                None => Work::new(&front),
            };
            self.works.insert(0, work);
            self.works.truncate(KEPT);
            (self.front, self.keys, self.hover, self.held) = (true, false, None, None);
            changed = true;
            view.waker().wake_after(PATIENCE + Duration::from_millis(2));
        }
        let back = front.active && !std::mem::replace(&mut self.active, front.active);
        let work = &mut self.works[0];
        work.fetch_soon |= back || !here;
        let sight = Sight {
            panel: front.panel,
            active: front.active,
            checks: work.checks_run(),
            github: work.here.as_ref().is_some_and(|state| state.refresh),
        };
        if here {
            work.clock.follow(now, front.pulse.clone(), sight);
        } else {
            work.clock.arrive(now, front.pulse.clone(), sight);
        }
        let lost = work.offline();
        if std::mem::replace(&mut work.lost, lost) != lost {
            changed = true;
            work.clock.back(now);
        }
        // Between a commit and its answer there is nothing true to read.
        if lost || work.doing().is_some() {
            return changed;
        }
        let slow = work.late(now);
        changed |= std::mem::replace(&mut work.slow, slow) != slow;
        let wondered = work.wondering();
        for look in [Look::Here, Look::There] {
            if !work.looking(look) && work.clock.wants(look, now) {
                work.read(view, look, &front, now);
            }
        }
        changed |= work.wondering() != wondered;
        // Its remote is looked at only where somebody looks at the panel,
        // and never while a question about it is open.
        if front.panel && front.active && !self.asking && work.fetch_due(now) {
            work.fetch(view, now);
        }
        if let Some(rest) = work.clock.rest(now, |look| work.looking(look)) {
            let at = now + rest;
            if self.alarm.is_none_or(|alarm| alarm > at) {
                view.waker().wake_after(rest + Duration::from_millis(2));
                self.alarm = Some(at);
            }
        }
        changed
    }

    /// A question that its preview came for, to ask now: of the workspace in
    /// front only.
    pub fn question(&mut self) -> Option<Asking> {
        self.work_mut()?.question.take()
    }

    /// Whether a question of the panel is open in the window.
    pub fn asking(&mut self, open: bool) {
        self.asking = open;
    }

    /// What the list of branches does with an event, while it is open.
    pub fn switching(&self) -> bool {
        self.switcher.is_some()
    }

    pub fn close_switcher(&mut self) {
        self.switcher = None;
    }

    pub fn switch_select_all(&mut self) {
        if let Some(switcher) = &mut self.switcher {
            switcher.select_all();
        }
    }

    pub fn switch_input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Option<Outcome> {
        let switcher = self.switcher.as_mut()?;
        Some(match switcher.input(view, event, size, scale) {
            Switched::Stay => Outcome::Stay,
            Switched::Close => {
                self.switcher = None;
                Outcome::Stay
            }
            Switched::To { name, new, remote, changed, current } => {
                let Some(switcher) = self.switcher.take() else { return Some(Outcome::Stay) };
                let label = if remote { name.split_once('/').map_or(name.clone(), |(_, short)| short.to_owned()) } else { name.clone() };
                let what = Asked::Switch { to: name.clone(), new };
                // The yes is to the list as it was read.
                let key = switcher.key().to_owned();
                let asking = Asking { connection: switcher.connection, id: switcher.id, what, title: String::new(), lines: Vec::new(), block: Vec::new(), accept: String::new(), check: None, key };
                if changed == 0 {
                    self.answered(view, asking, false);
                    return Some(Outcome::Stay);
                }
                let files = state::files(changed);
                let (verb, them, go) = if changed == 1 { ("is", "it", "It goes") } else { ("are", "them", "They go") };
                Outcome::Ask(Asking {
                    title: if new { format!("Make the branch “{}” and switch to it?", visible(&label)) } else { format!("Switch to {}?", visible(&label)) },
                    lines: vec![
                        (false, format!("{files} {verb} changed and not committed on {}. {go} along to {}, as Git takes {them}.", visible(&current), visible(&label))),
                        (false, format!("A file Git ignores where {} has a file of the same name is replaced by it, as Git does.", visible(&label))),
                    ],
                    accept: "Switch".into(),
                    check: Some(format!("Keep {them} on {} in Git’s stash instead", visible(&current))),
                    ..asking
                })
            }
        })
    }

    pub fn draw_switcher(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<super::renderer::Mark<'_>>) -> Option<Rect> {
        Some(self.switcher.as_ref()?.draw(size, scale, theme, marks))
    }

    pub fn describe_switcher(&self, size: (usize, usize), scale: f64) -> String {
        self.switcher.as_ref().map(|switcher| switcher.describe(size, scale)).unwrap_or_default()
    }

    /// Whether a message is written that has the keys.
    pub fn typing(&self) -> bool {
        self.keys && self.work().is_some_and(|work| work.form.is_some())
    }

    /// The keys go somewhere else. What was written stays.
    pub fn let_go(&mut self) {
        self.keys = false;
    }

    pub fn turns(&self) -> bool {
        self.work().is_some_and(Work::turns)
    }

    /// Whether a commit or a push is on its way anywhere.
    pub fn busy(&self) -> bool {
        self.works.iter().any(|work| work.doing().is_some())
    }

    /// Where a pull request of the workspace in front would go, and what was
    /// written for it before.
    pub fn request(&mut self) -> Option<(Connection, String, Way, Option<Draft>)> {
        let work = self.work_mut().filter(|work| !work.offline())?;
        let state = work.state.as_ref()?;
        let way = Way { repo: state.repo.clone(), branch: state.branch.clone(), base: state.base.clone() };
        Some((work.connection.clone(), work.id.clone(), way, work.request.take()))
    }

    /// The card is closed: the pull request is open, or could not be opened,
    /// or stays as it was written.
    pub fn requested(&mut self, connection: &Connection, id: &str, outcome: Option<Result<Pull, String>>, kept: Option<Draft>) {
        let Some(work) = self.works.iter_mut().find(|work| work.connection.same(connection) && work.id == id) else { return };
        work.request = kept;
        match outcome {
            Some(Ok(pull)) => {
                work.request = None;
                let Some(mut state) = work.here.clone() else { return };
                (state.pull, state.next, state.checked) = (Some(pull), Some(Step::View), true);
                state.reason.clear();
                work.take(Look::There, Ok(Answer { state, older: false }));
                // It knows the checks, and what else began with it.
                work.clock.again(Look::There);
            }
            Some(Err(reason)) => {
                work.fail(reason);
                work.clock.again(Look::There);
            }
            None => {}
        }
    }

    /// For the diff in the card: whether there is something new to read.
    pub fn told(&self) -> Told {
        let work = self.work();
        let state = work.and_then(|work| work.state.as_ref());
        let own = state.and_then(|state| state.commits.as_ref());
        Told { looks: work.map_or(0, |work| work.looks), branch: own.zip(state).map(|(own, state)| (own.key, state.since(own))) }
    }

    /// The diff of all of the branch of the workspace in front, and what
    /// it is called: the Files of its pull request.
    pub fn branch(&self) -> Option<(Shown, String)> {
        let state = self.work()?.state.as_ref()?;
        let own = state.commits.as_ref()?;
        Some((Shown::Branch(own.key), state.since(own)))
    }

    /// The workspace in front while a message is written for it: its
    /// computer and id, and the files the message is to tell of, none for
    /// what is staged.
    pub fn to_write(&self) -> Option<(Connection, String, Vec<String>)> {
        let work = self.work()?;
        let (form, state) = (work.form.as_ref()?, work.state.as_ref()?);
        Some((work.connection.clone(), work.id.clone(), form.named(&state.files)))
    }

    /// Why the agent has nothing to write about yet, if so.
    pub fn why_not_write(&self) -> Option<&'static str> {
        let work = self.work()?;
        let (form, state) = (work.form.as_ref()?, work.state.as_ref()?);
        if form.count(&state.files) == 0 {
            Some("Choose the files it is to tell of.")
        } else if !form.text.field.value.trim().is_empty() {
            Some("Empty the message to have it written anew.")
        } else {
            None
        }
    }

    /// Where the agent's button is, while a message is written.
    pub fn write_button(&self, look: &Seeing, theme: &Theme) -> Option<Rect> {
        self.scene(look, theme).place(Action::Write)
    }

    /// What an agent wrote for the message of a workspace, or why it did
    /// not: the words take the field as the person's own, to correct.
    pub fn written(&mut self, connection: &Connection, id: &str, written: Result<String, String>) {
        let Some(work) = self.works.iter_mut().find(|work| work.connection.same(connection) && work.id == id) else { return };
        let Some(form) = work.form.as_mut() else { return };
        match written {
            Ok(message) => {
                form.text = Editor::commit(message);
                form.edited();
            }
            Err(reason) => form.problem = Some(reason),
        }
    }

    /// What a diff of the workspace in front can be of, in the order the
    /// chip at the top of a diff lists them: what is not committed, all of
    /// the branch as a reviewer sees it, and each of its commits, newest
    /// first. Another source is another row here, with a `Shown` that the
    /// review knows how to ask for (see `Changes::call`).
    pub fn sources(&self) -> Vec<Source> {
        let Some(state) = self.work().and_then(|work| work.state.as_ref()) else { return Vec::new() };
        let mut sources = vec![Source {
            title: if state.files.is_empty() { "Uncommitted".into() } else { format!("Uncommitted   {}", state::files(state.files.len())) },
            shown: None,
            name: String::new(),
            heading: None,
        }];
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let Some(own) = state.commits.as_ref().filter(|own| !own.list.is_empty()) else {
            for commit in &state.recent {
                let subject: String = visible(&commit.subject).chars().take(72).collect();
                sources.push(Source {
                    title: format!("{subject}   {}", age(now, commit.time)),
                    shown: Some(Shown::Commit(commit.key)),
                    name: commit.subject.clone(),
                    heading: Some("Recent commits"),
                });
            }
            return sources;
        };
        let since = state.since(own);
        sources.push(Source { title: format!("This Branch   {}", visible(&since)), shown: Some(Shown::Branch(own.key)), name: since, heading: None });
        for commit in &own.list {
            let subject: String = visible(&commit.subject).chars().take(72).collect();
            sources.push(Source {
                title: format!("{subject}   {}", age(now, commit.time)),
                shown: Some(Shown::Commit(commit.key)),
                name: commit.subject.clone(),
                heading: Some("Commits"),
            });
        }
        sources
    }

    /// Whether the computer of the workspace in front is from before 0.17.
    pub fn older(&self) -> bool {
        self.work().is_some_and(|work| work.older)
    }

    /// The GitHub repository of the workspace in front, as its computer
    /// told it last: none where it has none (0.29, for an issue of it).
    pub fn repo(&self) -> Option<&str> {
        let work = self.work()?;
        work.state.as_ref().or(work.here.as_ref()).map(|state| state.repo.as_str()).filter(|repo| !repo.is_empty())
    }

    pub fn pill(&self) -> Option<Pill> {
        let state = self.work()?.state.as_ref()?;
        // A branch in the middle of a merge says so before what it changes.
        if let Some(paused) = &state.paused {
            return Some(Pill::Held(paused.unresolved.len(), paused.operation.doing()));
        }
        let state = Some(state).filter(|state| !state.files.is_empty())?;
        let told = state.complete && state.lines != (0, 0);
        Some(if told { Pill::Lines(state.lines.0, state.lines.1) } else { Pill::Files(state.files.len()) })
    }

    /// The workspace in front whose Git waits, and the word for its row:
    /// the files in conflict, or what it does.
    pub fn held(&self) -> Option<(String, String)> {
        let work = self.work()?;
        let paused = work.state.as_ref()?.paused.as_ref()?;
        let word = match paused.unresolved.len() {
            0 => paused.operation.doing().to_owned(),
            1 => "1 conflict".to_owned(),
            count => format!("{count} conflicts"),
        };
        Some((work.id.clone(), word))
    }

    /// The files of workspace `id` of `connection` changed where no pulse
    /// tells it (a chat's files taken back, 0.29): read again, as after a
    /// turn's end. One out of sight is read as it comes in front.
    pub fn files_changed(&mut self, connection: &Connection, id: &str) {
        if let Some(work) = self.works.first_mut().filter(|work| self.front && work.connection.same(connection) && work.id == id) {
            work.clock.again(Look::Here);
        }
    }

    pub fn refresh(&mut self) {
        if let Some(work) = self.work_mut() {
            work.trouble = None;
            work.clock.again(Look::Here);
            work.clock.again(Look::There);
        }
    }

    /// Takes a step: the window does the rest of it.
    pub fn take(&mut self, view: View, step: Step) -> Outcome {
        let Some(work) = self.work_mut().filter(|work| !work.offline() && work.doing().is_none()) else { return Outcome::Stay };
        (work.trouble, work.refused, work.notice) = (None, None, None);
        if step != Step::Discard {
            work.undo = None;
        }
        let Some(state) = work.state.clone() else { return Outcome::Stay };
        // A question is built from a preview read first, and its yes is to
        // that preview.
        let asking = |what: Asked, title: String, lines: Vec<(bool, String)>, accept: &str| Asking {
            connection: work.connection.clone(),
            id: work.id.clone(),
            what,
            title,
            lines,
            block: Vec::new(),
            accept: accept.into(),
            check: None,
            key: String::new(),
        };
        match step {
            Step::Commit | Step::CommitPush | Step::Amend => {
                if work.form.is_some() {
                    return Outcome::Stay;
                }
                let amend = step == Step::Amend;
                let mut form = if amend { Form::amending(&state.files) } else { Form::open(&state.files, work.draft.take()) };
                form.push = step == Step::CommitPush;
                (work.form, work.plan) = (Some(form), None);
                work.scroll = 0.;
                work.preview(view, amend);
                self.keys = true;
                Outcome::Stay
            }
            Step::Push => {
                work.plan = None;
                work.run(view, Some(Doing::Push), |connection, id| push(connection, id, None));
                Outcome::Stay
            }
            Step::Open => Outcome::Open,
            Step::View => work.pull().map_or(Outcome::Stay, |pull| Outcome::Page(u64::from(pull.number), pull.url.clone())),
            Step::Delete => Outcome::Delete,
            Step::Pull => {
                work.run(view, Some(Doing::Pull), onward::pull);
                Outcome::Stay
            }
            Step::Update => {
                work.run(view, Some(Doing::Update), onward::update);
                Outcome::Stay
            }
            Step::Continue => {
                work.run(view, Some(Doing::Continue), onward::go_on);
                Outcome::Stay
            }
            Step::Rebase => {
                let base = visible(state.base_name());
                let lines = vec![
                    (false, format!("The commits of {} are made again, one by one, on top of the newest of {base}.", visible(&state.branch))),
                    (false, "The branch is not on its remote yet, so nothing there changes. A conflict pauses the rebase until it is resolved.".into()),
                    (false, format!("A file Git ignores where {base} has a file of the same name is replaced by it, as Git does.")),
                ];
                let asking = asking(Asked::Rebase, format!("Rebase onto {base}?"), lines, "Rebase");
                work.run(view, Some(Doing::Reading), move |connection, id| onward::asked(connection, id, "update", asking, |asking, _| Ok(asking)));
                Outcome::Stay
            }
            Step::Replace => {
                // Its words and the remote's place come from the preview.
                let asking = asking(Asked::Replace { lease: String::new() }, "Replace the remote branch?".into(), Vec::new(), "Push and Replace");
                work.run(view, Some(Doing::Reading), move |connection, id| onward::asked(connection, id, "push", asking, onward::replacing));
                Outcome::Stay
            }
            Step::Abort => {
                let Some(paused) = &state.paused else { return Outcome::Stay };
                let verb = paused.operation.word();
                let lines = vec![(false, format!("The branch and its files go back to how they were before the {verb} began, and so do changes made since it stopped to the files it brought."))];
                let lost = paused.unresolved.len() < paused.conflicts.len() || paused.conflicts.is_empty() || !paused.settled.is_empty();
                let asking = asking(Asked::Abort, format!("Abort the {verb}?"), lines, &format!("Abort {}", capital(verb)));
                // What an agent resolved since the panel was read is lost too:
                // the preview tells, and the yes is to it.
                work.run(view, Some(Doing::Reading), move |connection, id| {
                    onward::asked(connection, id, "abort", asking, move |mut asking, body| {
                        let resolved = projects_read(body).and_then(|root| projects_array(&root, "resolved").map(|files| !files.is_empty())).unwrap_or(false);
                        if lost || resolved {
                            asking.lines.push((true, "What was resolved so far is lost.".into()));
                        }
                        Ok(asking)
                    })
                });
                Outcome::Stay
            }
            Step::Discard => {
                let files: Vec<String> = state.files.iter().flat_map(state::Row::paths).map(str::to_owned).collect();
                self.discard(view, files)
            }
            Step::Fetch => {
                if work.fetchable() {
                    work.fetch_asked = true;
                    work.notice = Some((format!("Fetching from {}…", visible(&state.remote)), None));
                    work.fetch(view, Instant::now());
                }
                Outcome::Stay
            }
            Step::Switch => {
                work.run(view, Some(Doing::Branches), onward::branches);
                Outcome::Stay
            }
        }
    }

    /// Asks before files are discarded: these, as the panel lists them, and
    /// the old name of a renamed one with it.
    pub fn discard(&mut self, view: View, files: Vec<String>) -> Outcome {
        let Some(work) = self.work_mut().filter(|work| !work.offline() && work.doing().is_none()) else { return Outcome::Stay };
        let Some(state) = work.state.as_ref().filter(|state| state.onward && state.paused.is_none()) else { return Outcome::Stay };
        let files: Vec<String> = state.files.iter().filter(|row| row.paths().any(|path| files.iter().any(|file| file == path))).flat_map(state::Row::paths).map(str::to_owned).collect();
        if files.is_empty() {
            return Outcome::Stay;
        }
        let asking = Asking {
            connection: work.connection.clone(),
            id: work.id.clone(),
            what: Asked::Discard(files),
            title: String::new(),
            lines: Vec::new(),
            block: Vec::new(),
            accept: String::new(),
            check: None,
            key: String::new(),
        };
        // The files as they are now are what the yes discards, and what the
        // question says: one written to after the question opened stops it.
        work.run(view, Some(Doing::Reading), move |connection, id| onward::asked(connection, id, "discard", asking, onward::discarding));
        Outcome::Stay
    }

    /// What the menu of a changed file offers to discard: it, or the files
    /// ticked for a commit where it is one of several.
    pub fn discards(&self, path: &str) -> Option<(String, Vec<String>)> {
        let work = self.work().filter(|work| !work.offline() && work.doing().is_none())?;
        let state = work.state.as_ref().filter(|state| state.onward && state.paused.is_none())?;
        let row = state.files.iter().find(|row| row.path == path)?;
        if let Some(form) = work.form.as_ref().filter(|form| form.chosen(row) && form.count(&state.files) > 1) {
            let chosen: Vec<String> = state.files.iter().filter(|row| form.chosen(row)).flat_map(state::Row::paths).map(str::to_owned).collect();
            return Some((format!("Discard Changes to {} Chosen Files…", form.count(&state.files)), chosen));
        }
        // A deleted file comes back, as VS Code and Orca say it.
        let title = if row.status == 'D' { "Restore File…" } else { "Discard Changes…" };
        Some((title.into(), row.paths().map(str::to_owned).collect()))
    }

    /// What the menu of a file in conflict offers: the ways its row offers
    /// (as Orca, VS Code and GitHub Desktop offer them), the file as it is,
    /// and what each side changed; of a settled file, the way back.
    pub fn resolutions(&self, path: &str) -> Vec<(String, &'static str)> {
        let Some(work) = self.work().filter(|work| !work.offline() && work.doing().is_none()) else { return Vec::new() };
        let Some(state) = work.state.as_ref().filter(|state| state.onward) else { return Vec::new() };
        let Some(paused) = &state.paused else { return Vec::new() };
        if let Some(settled) = paused.settled(path) {
            return if settled.undo { vec![("Undo Resolution".into(), "undo")] } else { Vec::new() };
        }
        if !paused.conflicts.iter().any(|file| file == path) {
            return Vec::new();
        }
        let kind = paused.kind(path);
        let mut offers = scene::takes(state, paused, path);
        if kind.has(false) && kind.has(true) {
            offers.push(("Mark as Resolved".into(), "keep"));
            for (name, theirs) in scene::sides(state, paused) {
                offers.push((format!("Show What {name} Changed"), if theirs { "see-theirs" } else { "see-ours" }));
            }
        }
        offers
    }

    /// The ways to settle a file in conflict, as its row offers them.
    pub fn takes(&self, path: &str) -> Vec<(String, &'static str)> {
        let Some(state) = self.work().filter(|work| !work.offline() && work.doing().is_none()).and_then(|work| work.state.as_ref()) else { return Vec::new() };
        state.paused.as_ref().filter(|paused| paused.conflicts.iter().any(|file| file == path)).map(|paused| scene::takes(state, paused, path)).unwrap_or_default()
    }

    /// Settles one file of a conflict at once: Undo puts it back as it was,
    /// hand edits too. Only markers that would be committed are asked about.
    pub fn settle(&mut self, view: View, path: String, how: &'static str) -> Outcome {
        let Some(work) = self.work_mut().filter(|work| !work.offline() && work.doing().is_none()) else { return Outcome::Stay };
        let Some(state) = work.state.as_ref() else { return Outcome::Stay };
        let Some(paused) = state.paused.as_ref() else { return Outcome::Stay };
        if let Some(theirs) = match how {
            "see-ours" => Some(false),
            "see-theirs" => Some(true),
            _ => None,
        } {
            let name = scene::sides(state, paused).into_iter().find(|(_, side)| *side == theirs).map(|(name, _)| name).unwrap_or_default();
            return Outcome::Show(Shown::Side(path, theirs), format!("What {name} changed"));
        }
        if how == "undo" {
            if !paused.settled(&path).is_some_and(|settled| settled.undo) {
                return Outcome::Stay;
            }
            work.run(view, Some(Doing::Unsettle), move |connection, id| onward::resolve(connection, id, "undo", &path));
            return Outcome::Stay;
        }
        if !paused.conflicts.contains(&path) {
            return Outcome::Stay;
        }
        let file = visible(path.rsplit('/').next().unwrap_or(&path));
        let marked = paused.unresolved.contains(&path) && how == "keep" && !paused.kind(&path).deleted();
        if !marked {
            work.run(view, Some(Doing::Settle), move |connection, id| onward::resolve(connection, id, how, &path));
            return Outcome::Stay;
        }
        let (title, lines, accept) = (
            format!("“{file}” still has Git’s markers. Mark it as resolved?"),
            vec![(true, "The markers are committed as they are.".to_owned())],
            "Mark as Resolved".to_owned(),
        );
        let asking = Asking { connection: work.connection.clone(), id: work.id.clone(), what: Asked::Settle { path, how }, title, lines, block: Vec::new(), accept, check: None, key: String::new() };
        work.run(view, Some(Doing::Reading), move |connection, id| onward::asked(connection, id, "resolve", asking, |asking, _| Ok(asking)));
        Outcome::Stay
    }

    /// Marks a file resolved whose blocks the conflict view resolved, no
    /// marker being left in it (0.31, the diff part's hook): no question,
    /// as there is nothing of Git's in it to commit by mistake.
    pub fn settle_resolved(&mut self, view: View, path: String) -> Outcome {
        let Some(work) = self.work_mut().filter(|work| !work.offline() && work.doing().is_none()) else { return Outcome::Stay };
        if !work.state.as_ref().and_then(|state| state.paused.as_ref()).is_some_and(|paused| paused.conflicts.contains(&path)) {
            return Outcome::Stay;
        }
        work.run(view, Some(Doing::Settle), move |connection, id| onward::resolve(connection, id, "keep", &path));
        Outcome::Stay
    }

    /// Stages a file, or one change of it (0.31, the diff part's hook): the
    /// changes part gives the Core's step; until it is joined, the panel
    /// says so.
    pub fn stage(&mut self, _view: View, staging: super::changes::Staging) -> Outcome {
        let Some(work) = self.work_mut() else { return Outcome::Stay };
        let _ = staging;
        work.notice = Some(("Staging from the diff comes with the panel’s staging steps.".into(), None));
        Outcome::Stay
    }

    /// Which files of the workspace in front have nothing staged yet (0.31,
    /// for the diff's "Stage this change").
    pub fn staging(&self) -> Vec<(String, bool)> {
        let Some(state) = self.work().and_then(|work| work.state.as_ref()) else { return Vec::new() };
        state.files.iter().map(|row| (row.path.clone(), !row.staged)).collect()
    }

    /// A paused merge, rebase, cherry-pick or revert as the conflict view
    /// shows it (0.31, the diff part's hook).
    pub fn merge_told(&self, agent: Option<String>) -> Option<super::changes::MergeTold> {
        use super::changes::{ConflictKind, MergeTold, ToldFile};
        use state::{Conflict, Operation};
        let state = self.work().and_then(|work| work.state.as_ref())?;
        let paused = state.paused.as_ref()?;
        let [(first, first_theirs), (second, _)] = scene::sides(state, paused);
        let (ours, theirs) = if first_theirs { (second, first) } else { (first, second) };
        let onto = visible(&paused.onto);
        let title = match paused.operation {
            Operation::Merge => format!("Merge of {onto}"),
            Operation::Rebase => format!("Rebase onto {onto}"),
            Operation::CherryPick => format!("Cherry-pick of “{onto}”"),
            Operation::Revert => format!("Revert of “{onto}”"),
        };
        let continues = format!("Continue {}", paused.operation.word());
        let mut paths: Vec<&String> = paused.conflicts.iter().collect();
        for settled in &paused.settled {
            if !paths.contains(&&settled.path) {
                paths.push(&settled.path);
            }
        }
        let files = paths
            .into_iter()
            .map(|path| {
                let settled = paused.settled(path);
                let kind = settled.map_or_else(|| paused.kind(path), |settled| settled.kind);
                // Ours is what is checked out: a rebase's is the other side.
                let kind = match kind {
                    Conflict::DeletedByThem => ConflictKind::DeletedThere,
                    Conflict::DeletedByUs => ConflictKind::DeletedHere,
                    Conflict::BothDeleted => ConflictKind::BothDeleted,
                    _ => ConflictKind::BothChanged,
                };
                let settled = settled.map(|settled| (scene::took(state, paused, settled), settled.undo));
                ToldFile { path: path.clone(), kind, settled }
            })
            .collect();
        Some(MergeTold { doing: paused.title(), title, continues, ours, theirs, files, agent })
    }

    /// The person said yes: the step is taken, if the workspace it was asked
    /// for is still the one in front. `checked` is the box of the question.
    pub fn answered(&mut self, view: View, asking: Asking, checked: bool) {
        let Some(work) = self.work_mut().filter(|work| work.connection.same(&asking.connection) && work.id == asking.id) else { return };
        if work.offline() || work.doing().is_some() {
            return;
        }
        let key = asking.key;
        match asking.what {
            Asked::Discard(files) => work.run(view, Some(Doing::Discard), move |connection, id| onward::discard(connection, id, &key, &files)),
            Asked::Abort => work.run(view, Some(Doing::Abort), move |connection, id| onward::confirm(connection, id, "abort", &key, &[])),
            Asked::Continue => work.run(view, Some(Doing::Continue), move |connection, id| onward::confirm(connection, id, "continue", &key, &[])),
            Asked::Rebase => work.run(view, Some(Doing::Rebase), move |connection, id| onward::confirm(connection, id, "update", &key, &["rebase"])),
            Asked::Replace { lease } => {
                work.run(view, Some(Doing::Replace), move |connection, id| onward::confirm(connection, id, "push", &key, &["replace", &lease]));
            }
            Asked::Switch { to, new } => work.run(view, Some(Doing::Switch), move |connection, id| onward::switch(connection, id, &key, &to, new, checked)),
            Asked::Settle { path, how } => work.run(view, Some(Doing::Settle), move |connection, id| onward::confirm(connection, id, "resolve", &key, &[how, &path])),
        }
    }

    fn commit(&mut self, view: View) {
        let Some(work) = self.work_mut().filter(|work| !work.offline() && work.doing().is_none()) else { return };
        let (Some(form), Some(state)) = (&mut work.form, &work.state) else { return };
        if !form.ready(&state.files) {
            return;
        }
        (form.problem, form.refused) = (None, None);
        let (message, files) = (form.text.field.value.trim().to_owned(), form.named(&state.files));
        let place = (state.branch.clone(), state.head.clone());
        let key = form.preview.as_ref().map(|preview| preview.key.clone());
        let (amend, push_too) = (form.amend, form.push);
        let doing = if amend { Doing::Amend } else { Doing::Commit };
        work.run(view, Some(doing), move |connection, id| commit(connection, id, key, &place, &message, &files, amend, push_too));
    }

    fn put_away(&mut self) {
        self.keys = false;
        if let Some(work) = self.work_mut() {
            work.plan = None;
            work.put_away();
        }
    }

    fn press(&mut self, view: View, action: Action, scene: &Scene) -> Outcome {
        let Some(work) = self.work_mut() else { return Outcome::Stay };
        if action == Action::Update {
            return Outcome::Update;
        }
        let Some(state) = &work.state else { return Outcome::Stay };
        match action {
            Action::Update => {}
            Action::Next => return state.next.map_or(Outcome::Stay, |step| self.take(view, step)),
            Action::More => {
                let mut steps: Vec<(Step, String)> = state.others(work.leaves).into_iter().map(|step| (step, state.says(step))).collect();
                if work.fetchable() {
                    let since = work.fetched.map(|at| Instant::now().duration_since(at).as_secs() / 60);
                    let age = match since {
                        None => "not fetched yet".to_owned(),
                        Some(0) => "fetched just now".to_owned(),
                        Some(1) => "fetched a minute ago".to_owned(),
                        Some(minutes) => format!("fetched {minutes} minutes ago"),
                    };
                    steps.push((Step::Fetch, format!("{}   {age}", state.says(Step::Fetch))));
                }
                // Under the button, or its caret alone where nothing else is to do.
                let under = scene.place(Action::Next).or_else(|| scene.place(Action::More));
                return under.map_or(Outcome::Stay, |rect| Outcome::Menu(steps, rect));
            }
            Action::Pull => return work.pull().map_or(Outcome::Stay, |pull| Outcome::Page(u64::from(pull.number), pull.url.clone())),
            Action::Message => {}
            Action::Write => return Outcome::Write,
            Action::Cancel => self.put_away(),
            Action::Commit => self.commit(view),
            Action::Push => {
                if let Some(plan) = work.plan.take() {
                    work.run(view, Some(Doing::Push), |connection, id| push(connection, id, Some(plan.key)));
                }
            }
            Action::Turn(at) => {
                if let (Some(form), Some(row)) = (&mut work.form, state.files.get(at)) {
                    form.turn(row);
                }
            }
            Action::File(at) => return state.files.get(at).map_or(Outcome::Stay, |row| Outcome::Show(Shown::File(row.path.clone()), String::new())),
            Action::Take(at, how) => {
                let Some(row) = state.files.get(at) else { return Outcome::Stay };
                let path = row.path.clone();
                return self.settle(view, path, how);
            }
            Action::Unsettle(at) => {
                let Some(row) = state.files.get(at) else { return Outcome::Stay };
                let path = row.path.clone();
                return self.settle(view, path, "undo");
            }
            Action::Resolve(at) => {
                let (Some(row), Some(rect)) = (state.files.get(at), scene.place(Action::Resolve(at))) else { return Outcome::Stay };
                return Outcome::Resolve(row.path.clone(), rect);
            }
            Action::Hand => {
                if let Some(paused) = &state.paused {
                    return Outcome::Hand(onward::conflict_words(state, paused));
                }
                let words = match &work.form {
                    Some(form) => form.refused.as_ref().map(|said| onward::refusal_words(state, said, Some(&form.text.field.value), &form.named(&state.files))),
                    None => work.refused.as_ref().map(|said| onward::refusal_words(state, said, None, &[])),
                };
                return words.map_or(Outcome::Stay, Outcome::Hand);
            }
            Action::Continue => return self.take(view, Step::Continue),
            Action::Abort => return self.take(view, Step::Abort),
            Action::Undo => {
                if let Some(undo) = work.undo.take().filter(|_| !work.offline() && work.doing().is_none()) {
                    work.notice = None;
                    work.run(view, Some(Doing::Restore), move |connection, id| onward::restore(connection, id, &undo.stash));
                }
            }
            Action::Allow => {
                if let Some(hash) = state.programs.as_ref().map(|programs| programs.hash.clone()).filter(|_| !work.offline() && work.doing().is_none()) {
                    (work.notice, work.trouble, work.scroll) = (None, None, 0.);
                    work.run(view, Some(Doing::Allow), move |connection, id| onward::allow_programs(connection, id, &hash));
                }
            }
            Action::Disallow => {
                if state.programs_allowed && !work.offline() && work.doing().is_none() {
                    (work.notice, work.trouble, work.scroll) = (None, None, 0.);
                    work.run(view, Some(Doing::Disallow), onward::forget_programs);
                }
            }
            Action::Settings => {
                let file = state.programs.as_ref().map(|programs| programs.file.clone()).filter(|file| !file.is_empty() && !work.connection.remote());
                return file.map_or(Outcome::Stay, Outcome::Reveal);
            }
            Action::Restore => {
                if let Some((stash, _)) = state.kept.clone().filter(|_| !work.offline() && work.doing().is_none()) {
                    work.notice = None;
                    work.run(view, Some(Doing::Restore), move |connection, id| onward::restore(connection, id, &stash));
                }
            }
            Action::Own | Action::Single(_) => {
                let Some(own) = &state.commits else { return Outcome::Stay };
                return match action {
                    Action::Single(at) => own.list.get(at).map_or(Outcome::Stay, |commit| Outcome::Show(Shown::Commit(commit.key), commit.subject.clone())),
                    _ => Outcome::Show(Shown::Branch(own.key), state.since(own)),
                };
            }
        }
        Outcome::Stay
    }

    /// Whether an event is for the panel, and what comes of it.
    pub fn input(&mut self, view: View, event: &Event, look: &Seeing, theme: &Theme) -> Option<Outcome> {
        if let Event::Mouse(mouse) = event {
            return self.mouse(view, mouse, look, theme);
        }
        if let Event::Scroll(scroll) = event
            && look.area.contains(scroll.x, scroll.y)
        {
            let scene = self.scene(look, theme);
            let keys = scene.place(Action::Message).filter(|field| field.contains(scroll.x, scroll.y));
            let work = self.work_mut()?;
            match (keys, &work.form) {
                (Some(field), Some(form)) if form.text.height(field.width, look.scale) > field.height => {
                    form.text.scroll(scroll.dy, scroll.precise, field, look.scale);
                }
                _ => {
                    let by = if scroll.precise { scroll.dy * look.scale } else { scroll.dy * 30. * look.scale };
                    work.scroll = (work.scroll - by).clamp(0., scene.most);
                }
            }
            self.hover = None;
            view.request_frame();
            return Some(Outcome::Stay);
        }
        if matches!(event, Event::Left | Event::Focus(false) | Event::Resized { .. }) {
            (self.hover, self.held) = (None, None);
            view.request_frame();
        }
        if !self.typing() {
            return None;
        }
        match event {
            Event::Command(number) => match Command::numbered(*number)? {
                Command::SelectAll => self.work_mut()?.form.as_mut()?.text.select_all(),
                Command::CloseTerminal => self.put_away(),
                _ => return None,
            },
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Copy => {
                let field = self.scene(look, theme).place(Action::Message);
                // While the commit is made its words are no more to change.
                if let Some(field) = field {
                    self.write(view, event, field, look.scale);
                }
            }
            _ => return None,
        }
        view.request_frame();
        Some(Outcome::Stay)
    }

    fn write(&mut self, view: View, event: &Event, field: Rect, scale: f64) {
        let Some(form) = self.work_mut().and_then(|work| work.form.as_mut()) else { return };
        let before = form.text.field.value.clone();
        let fits = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => match Self::meant(key) {
                Some(Action::Cancel) => return self.put_away(),
                Some(_) => return self.commit(view),
                None if !key.composing && matches!(key.code, 0x24 | 0x4c) => form.text.insert("\n"),
                None if !key.composing && key.code == 0x30 => true,
                None => form.text.key(view, key, field, scale),
            },
            Event::Text(words) | Event::Paste(words) => form.text.insert(words),
            Event::Marked { text, selected } => {
                form.text.field.composing.clone_from(text);
                form.text.field.composing_cursor = *selected;
                true
            }
            Event::Copy => {
                if let Some(words) = form.text.field.selected_text() {
                    let _ = view.set_pasteboard_text(words);
                }
                true
            }
            _ => true,
        };
        if form.text.field.value != before {
            form.edited();
        }
        if !fits {
            form.problem = Some("A commit message holds up to 24 KB.".into());
        }
    }

    fn meant(key: &Key) -> Option<Action> {
        let primary = key.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0;
        match key.code {
            _ if key.composing || key.repeat => None,
            0x35 => Some(Action::Cancel),
            0x24 | 0x4c if primary => Some(Action::Commit),
            _ => None,
        }
    }

    fn mouse(&mut self, view: View, mouse: &Mouse, look: &Seeing, theme: &Theme) -> Option<Outcome> {
        let inside = look.area.contains(mouse.x, mouse.y);
        let scene = self.scene(look, theme);
        if let Some(field) = scene.place(Action::Message)
            && let Some(form) = self.work_mut().and_then(|work| work.form.as_mut())
            && form.text.mouse(mouse, field, look.scale)
        {
            self.keys = true;
            view.request_frame();
            return Some(Outcome::Stay);
        }
        let at = scene.at(mouse.x, mouse.y);
        let second = mouse.button == 1 || cfg!(target_os = "macos") && mouse.button == 0 && mouse.modifiers & modifiers::CONTROL != 0;
        match mouse.kind {
            MouseKind::Moved | MouseKind::Dragged => {
                let over = at.filter(|_| inside);
                if std::mem::replace(&mut self.hover, over) != over {
                    view.request_frame();
                }
                if mouse.kind == MouseKind::Dragged {
                    return self.held.is_some().then_some(Outcome::Stay);
                }
                if !inside {
                    return None;
                }
                window::set_pointer(match over {
                    Some(Action::Message) => Pointer::Text,
                    Some(_) => Pointer::Link,
                    None => Pointer::Arrow,
                });
                let tip = over.and_then(|action| scene::tip(self.work()?, action));
                view.tool_tip(tip.as_deref());
                Some(Outcome::Stay)
            }
            MouseKind::Down if !inside => {
                // Whatever else is pressed has the keys from then on.
                if std::mem::take(&mut self.keys) {
                    view.request_frame();
                }
                None
            }
            MouseKind::Down if second => {
                let row = match at {
                    Some(Action::File(at) | Action::Turn(at) | Action::Take(at, _) | Action::Resolve(at) | Action::Unsettle(at)) => self.work()?.state.as_ref()?.files.get(at),
                    _ => None,
                };
                Some(row.map_or(Outcome::Stay, |row| Outcome::About(row.path.clone(), row.status == 'D')))
            }
            MouseKind::Down if mouse.button == 0 => {
                self.held = at;
                view.request_frame();
                // A menu opens on the press, as everywhere.
                if let Some(action @ (Action::More | Action::Resolve(_))) = at {
                    self.held = None;
                    return Some(self.press(view, action, &scene));
                }
                Some(Outcome::Stay)
            }
            MouseKind::Up => {
                let held = self.held.take()?;
                view.request_frame();
                // The second click of a double click does nothing more but
                // to turn a box back.
                let counts = mouse.clicks <= 1 || matches!(held, Action::Turn(_));
                Some(if at == Some(held) && counts { self.press(view, held, &scene) } else { Outcome::Stay })
            }
            _ => inside.then_some(Outcome::Stay),
        }
    }

    /// Draws it, and tells where the caret is.
    pub fn draw(&self, look: &Seeing, theme: &Theme, marks: &mut Vec<super::renderer::Mark<'_>>) -> Option<Rect> {
        let scene = self.scene(look, theme);
        marks.extend(scene.marks);
        scene.caret
    }

    pub fn describe(&self, look: &Seeing, theme: &Theme) -> String {
        self.scene(look, theme).words
    }
}
