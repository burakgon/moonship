//! The panel's Changes: what is different in the workspace in front, how far
//! its branch got, and one button that names the next step. Each workspace
//! keeps what was read and what was typed for it as long as the window is
//! open, so that coming back to one shows it at once.
pub mod choices;
mod clock;
mod form;
mod onward;
mod said;
mod scene;
mod several;
mod state;
mod switch;
mod words;
#[cfg(test)]
mod tests;
use super::{changes::{Beside, Shown, Told}, connection::Connection, pull_request::{Draft, Way}, menus::Command, multiline::Editor, projects::{Repository, request}, sidebar::{Goes, Rect}, text_field::visible, theme::Theme};
use crate::{projects, review};
pub use clock::Pulse;
use clock::{Clock, Look, Sight};
use desktop::window::{self, Event, Key, KeyKind, Mouse, MouseKind, Pointer, View, modifiers};
use form::Form;
use scene::{Action, On, Scene, capital};
use crate::app::projects::{array as projects_array, read as projects_read};
pub use scene::{Look as Seeing, short};
pub use state::{Commit, Opens, Pull, Step, age};
pub use onward::{Stash, back_to, goes_back};
pub use several::{All, together};
use several::{Named, Several};
use state::{Checks, Place, Plan, Preview, Seen, Standing, State};
pub use words::KIND as WORDS;
use onward::{Branches, Fetched};
pub use switch::{Switcher, Switched};
use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How many workspaces are kept, the one in front among them.
const KEPT: usize = 32;
const LOST: &str = "The connection broke off. Refresh to see where this stands.";
/// Why no more words go in a commit's message.
const MOST: &str = "A commit message holds up to 24 KB.";
/// How long nothing is said while the first look is taken.
const PATIENCE: Duration = Duration::from_millis(300);

/// The workspace in front, as the window knows it.
#[derive(Clone)]
pub struct Front {
    pub connection: Connection,
    /// Its row in the list, and the repository the panel is about: with one
    /// repository the same.
    pub row: String,
    pub id: String,
    /// Its repositories, where the row tells them.
    pub repositories: Vec<Repository>,
    /// Its folder has no Git, and no repository in it is its project's: how
    /// many there are is asked for.
    pub bare: bool,
    /// The repository whose diff is in front, by its id.
    pub shown: Option<String>,
    /// Where a computer from before 0.17 is asked: a Terminal, if one of
    /// the workspace is open, and the folder it works in.
    pub terminal: Option<u32>,
    pub folder: String,
    /// It can be deleted. A project's own folder stays.
    pub leaves: bool,
    pub pulse: Pulse,
    pub panel: bool,
    pub active: bool,
    pub keeps_up: bool,
    /// Since 0.31, from the settings: what a branch the panel makes starts
    /// with, and what happens on the default branch.
    pub prefix: String,
    pub on_default: choices::OnDefault,
    /// Of work without a project inside a repository: the repository's
    /// name, whose whole working tree Changes reads and acts on (0.31).
    pub whole: Option<String>,
    /// Its folder is a home, or the whole disk, which is never made a
    /// repository.
    pub plain: bool,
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
    /// Since 0.31: a file goes into the index or out of it; the stash; a
    /// commit's menu; a repository's beginning; more commits.
    Stage,
    Stash,
    Revert,
    Pick,
    Checkout,
    Init,
    Publish,
    Paging,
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
            Self::Stage => "Staging…",
            Self::Stash => "Stashing…",
            Self::Revert => "Reverting…",
            Self::Pick => "Cherry-picking…",
            Self::Checkout => "Checking out…",
            Self::Init => "Making the repository…",
            Self::Publish => "Publishing…",
            Self::Paging => "Reading commits…",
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
    /// Since 0.31: the index changed, and the message being written stays.
    Staged(Option<Box<State>>),
    /// A commit went, and the push after it did not, or asks first: what
    /// came of the push, and where the commit left the workspace.
    Committed(Box<Done>, Option<Box<State>>),
    /// The stash's entries, for its menu.
    Stashes(Vec<onward::Stash>),
    /// More commits of the branch, and whether there are more still.
    Commits(Vec<state::Commit>, bool),
}

/// Files, or one change of a file, into the index or out of it.
enum Indexing {
    /// By the Core's verb; no path is every file.
    Files(&'static str, Vec<String>),
    /// One change of a file, or that change out again: as the diff shows
    /// it, without its whitespace where the diff hides that.
    Change { path: String, shown: String, out: bool, loose: bool },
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
    /// A commit or a push in several repositories began it, and goes on by
    /// how it ends.
    round: bool,
}

/// How a step ended that one in several repositories began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    Went,
    /// It was refused, or waits for a yes.
    Stopped,
    /// Its answer was lost: it may have gone.
    Unknown,
}

struct Work {
    connection: Connection,
    /// The row it is of, and the repository of that every step goes to: with
    /// one repository the same.
    row: String,
    id: String,
    /// Of work without a project inside a repository: the repository's name.
    whole: Option<String>,
    plain: bool,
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
    /// How often the files were read, and how often GitHub answered.
    looks: u64,
    answers: u64,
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
    /// The message of a commit in several repositories, as it took the field
    /// of this one, and what was typed there for this one alone: that is
    /// there again once the other has gone.
    given: Option<String>,
    own: Vec<Editor>,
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
    /// Since 0.31: commits read with Show more, after those of the answer,
    /// and whether there are more still (none: as the answer says).
    paged: Vec<state::Commit>,
    paged_more: Option<bool>,
    /// "Make a branch first" as the person left it; none: as the settings
    /// say.
    branch_first: Option<bool>,
    /// The message is being written for a commit that goes once it is, and
    /// it was written: the commit goes at the next look.
    commit_written: bool,
    commit_go: bool,
    /// Whether the message an agent writes is an amend's.
    writes_amend: bool,
    /// Pressed while a step ran: into the index after it, in their order.
    stages: VecDeque<Indexing>,
    /// The message opened by itself: its preview is to be read.
    preview_due: bool,
    /// The commit that waits for its message is pushed too.
    commit_push: bool,
    /// The repository's own programs, by their fingerprint, allowed at the
    /// press of a commit: allowed first, in the commit's step.
    allowing: Option<String>,
    /// What the settings say of new branches and of the default branch.
    prefix: String,
    on_default: choices::OnDefault,
    /// The stash's entries, read for "Show stashes".
    stashes: Option<Vec<onward::Stash>>,
    /// "Commit, push and open pull request…": the form of a pull request
    /// opens once the commit and the push are done.
    open_after: bool,
    opening: bool,
    /// The folder it is in, for a name on GitHub.
    folder: String,
    /// A commit to cherry-pick, while the branches it can go onto are read;
    /// then those branches, for the window's menu.
    picking: Option<(String, String)>,
    onto: Option<(String, String, Vec<String>)>,
    /// How the step ended that one in several repositories began here, until
    /// that takes it. Nothing else that ends here says anything of it.
    ended: Option<Ended>,
    /// A commit was made: with a later read than this one it shows whether
    /// it left anything to commit.
    leaves_none: Option<u64>,
    /// Whether that commit was pushed too.
    pushed: bool,
}

impl Work {
    fn repo(&self) -> Option<&str> {
        self.state.as_ref().or(self.here.as_ref()).map(|state| state.repo.as_str()).filter(|repo| !repo.is_empty())
    }

    fn new(front: &Front) -> Self {
        Self {
            connection: front.connection.clone(),
            row: front.row.clone(),
            id: front.id.clone(),
            whole: front.whole.clone(),
            plain: front.plain,
            leaves: front.leaves,
            here: None,
            seen: None,
            state: None,
            unread: None,
            guidance: String::new(),
            trouble: None,
            older: false,
            looks: 0,
            answers: 0,
            asked: None,
            lost: false,
            since: Instant::now(),
            slow: false,
            clock: Clock::default(),
            readings: [None, None],
            job: None,
            form: None,
            draft: None,
            given: None,
            own: Vec::new(),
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
            paged: Vec::new(),
            paged_more: None,
            branch_first: None,
            commit_written: false,
            commit_go: false,
            writes_amend: false,
            stages: VecDeque::new(),
            preview_due: false,
            commit_push: false,
            allowing: None,
            prefix: front.prefix.clone(),
            on_default: front.on_default,
            stashes: None,
            open_after: false,
            opening: false,
            folder: front.folder.clone(),
            picking: None,
            onto: None,
            ended: None,
            leaves_none: None,
            pushed: false,
        }
    }

    /// The commits the panel lists: the branch's own, or the newest of
    /// what is checked out, and those Show more brought.
    fn commits_shown(&self) -> Vec<state::Commit> {
        let Some(state) = &self.state else { return Vec::new() };
        let own = state.commits.as_ref().map(|own| own.list.as_slice()).filter(|list| !list.is_empty()).unwrap_or(&state.recent);
        own.iter().chain(&self.paged).cloned().collect()
    }

    /// Whether Show more has more to bring.
    fn more_left(&self) -> bool {
        let Some(state) = &self.state else { return false };
        self.paged_more.unwrap_or_else(|| state.commits.as_ref().is_some_and(|own| own.more) || state.commits.as_ref().is_none_or(|own| own.list.is_empty()) && state.recent.len() >= 20)
    }

    /// The step on the panel's one blue button: the computer's, or with
    /// nowhere to push and nothing to commit, publishing.
    fn primary(&self) -> Option<Step> {
        let state = self.state.as_ref()?;
        match state.next {
            Some(step) => Some(step),
            // Waiting for the repository's own programs: the step stays, and
            // asks at its press (the banner says why).
            None if state.programs.is_some() && state.paused.is_none() && !state.files.is_empty() => Some(Step::Commit),
            None if state.git && state.remoteless && state.files.is_empty() && state.paused.is_none() && !state.branch.is_empty() && !state.head.is_empty() => Some(Step::Publish),
            None => None,
        }
    }

    /// Whether "Make a branch first" is offered on the default branch: in a
    /// project's own folder a commit just goes there where the settings
    /// say so.
    fn offers_branch(&self) -> bool {
        self.leaves || self.on_default != choices::OnDefault::Commit
    }

    /// Whether the next commit goes on a branch of its own, on the default
    /// branch: as the person left the tick, else on in a workspace and as
    /// the settings say in a project's own folder.
    fn branch_first(&self) -> bool {
        self.offers_branch() && self.branch_first.unwrap_or(self.leaves || self.on_default == choices::OnDefault::Branch)
    }

    /// The name of the branch "Make a branch first" makes: the settings'
    /// beginning and the message's first words, or the first staged file's.
    fn new_branch(&self, state: &State) -> String {
        let message = self.form.as_ref().map(|form| form.text.field.value.clone()).unwrap_or_default();
        let from_file = || state.files.iter().find(|row| row.staged).and_then(|row| row.path.rsplit('/').next()).map(|name| name.split('.').next().unwrap_or(name).to_owned()).unwrap_or_default();
        let words = if message.trim().is_empty() { from_file() } else { message.lines().next().unwrap_or_default().to_owned() };
        let mut slug = String::new();
        for word in words.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).take(6) {
            if slug.len() + word.len() > 40 {
                break;
            }
            if !slug.is_empty() {
                slug.push('-');
            }
            slug.push_str(&word.to_ascii_lowercase());
        }
        if slug.is_empty() {
            slug.push_str("changes");
        }
        format!("{}{slug}", self.prefix)
    }

    /// A name for the repository on GitHub: its folder's, as GitHub takes
    /// names.
    fn folder_name(&self) -> String {
        let last = self.folder.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        let name: String = last.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '-' }).collect();
        let name = name.trim_matches(['-', '.']).to_owned();
        if name.is_empty() { "repository".into() } else { name }
    }

    /// The repository on GitHub, where its commits can be opened.
    fn web(&self) -> Option<String> {
        let repo = &self.state.as_ref()?.repo;
        let fine = repo.split('/').count() == 2 && repo.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b));
        fine.then(|| format!("https://github.com/{repo}"))
    }

    fn is(&self, front: &Front) -> bool {
        self.id == front.id && self.beside(front)
    }

    /// Whether it is of the same row.
    fn beside(&self, front: &Front) -> bool {
        self.connection.same(&front.connection) && self.row == front.row
    }

    fn doing(&self) -> Option<Doing> {
        self.job.as_ref().and_then(|job| job.what)
    }

    /// Whether the last commit is amended here, and not the next one made.
    fn amends(&self) -> bool {
        self.form.as_ref().is_some_and(|form| form.amend)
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
                    self.answers += 1;
                }
            }
            // The branch moved under it: look once more.
            (Look::There, Err(reason)) if reason == projects::CHANGED => self.clock.again(Look::There),
            (Look::There, Err(reason)) => self.guidance = reason,
        }
        self.settle();
    }

    /// Its page read how its pull request stands, later than GitHub was asked
    /// here. Merged or closed since, it is for GitHub to say what comes next.
    fn saw_pull(&mut self, mark: &super::pull_marks::Mark) {
        let known = self.seen.as_mut().and_then(|seen| seen.state.pull.as_mut());
        let Some(pull) = known.filter(|pull| u64::from(pull.number) == mark.number) else { return };
        let before = pull.clone();
        pull.stands(&mark.state, &mark.checks);
        if pull.state != before.state {
            self.clock.again(Look::There);
        }
        if *pull != before {
            self.settle();
        }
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
        // The repository's own programs were allowed, asked for again, or
        // changed: what a step said of them before no longer holds, and the
        // notice over the changes says what does.
        // What else stopped the step that allowed them stays said.
        let programs = |state: &State| (state.programs.as_ref().map(|programs| programs.hash.clone()), state.programs_allowed);
        if self.state.as_ref().is_some_and(|before| programs(before) != programs(&state)) {
            let of_them = |reason: &str| programs_refusal(reason) || reason.contains("until you allow it in the Moonship window");
            if self.trouble.as_ref().is_some_and(|(reason, _)| of_them(reason)) {
                (self.trouble, self.refused) = (None, None);
            }
            if let Some(form) = &mut self.form
                && form.problem.as_deref().is_some_and(of_them)
            {
                (form.problem, form.refused) = (None, None);
            }
        }
        // An amend is of the commit that was the last as it was opened: with
        // another there, neither its words nor its files are that one's.
        if self.doing().is_none() && self.form.as_ref().is_some_and(|form| form.amend && form.of != here.head) {
            self.form = None;
            self.notice.get_or_insert_with(|| ("The last commit is another one now: the amend was closed.".into(), None));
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
        // Nothing to commit any more: the form has nothing to offer. Nor
        // where Git waits in the middle of something: its files are settled
        // first, and what was written is there again after.
        if (state.files.is_empty() && !self.amends() || state.paused.is_some()) && self.doing().is_none() {
            self.put_away();
        }
        // The message is always open where there is something to commit
        // (0.31), but not while Git waits in the middle of something.
        if !state.files.is_empty() && state.paused.is_none() && self.form.is_none() && !self.older {
            self.form = Some(Form::open(self.next_words()));
            // Its preview proposes a first commit's words: asked at the
            // next look, with the window at hand.
            self.preview_due = true;
        }
        self.state = Some(state);
    }

    /// Puts the form away. What was written stays for the next time, as
    /// does what was put by for an amend.
    fn put_away(&mut self) {
        if let Some(form) = self.form.take() {
            self.draft = form.draft().or_else(|| self.draft.take());
            // Its preview is wanted no more; a step on its way is not the
            // form's to end.
            if self.doing().is_none() {
                self.job = None;
            }
        }
    }

    fn fail(&mut self, reason: String) {
        self.notice = None;
        // A step its repository's own programs stopped: the banner over the
        // changes says it, with Allow and Details…, as the repository is read
        // anew now. Nothing of it stays as a red line (0.31): the long words
        // are for where nobody can allow, the command line and the phones.
        if programs_refusal(&reason) {
            if let Some(form) = &mut self.form {
                form.problem = None;
            }
            self.clock.again(Look::Here);
            return;
        }
        match (&mut self.form, &self.here) {
            (Some(form), _) => form.problem = Some(reason),
            (None, Some(here)) => self.trouble = Some((reason, here.place())),
            (None, None) => self.unread = Some(reason),
        }
    }

    /// A hook refused: why, and what it said, for the agent.
    fn refuse(&mut self, reason: String, said: String) {
        // Its reason first, as the hook said it: the first line that says
        // something, in the panel's words around it (0.31).
        let line = crate::review::ship::refusal_plain(&said).lines().map(str::trim).find(|line| line.chars().any(char::is_alphanumeric)).map(|line| line.chars().take(160).collect::<String>());
        let reason = match line {
            Some(line) if reason == crate::review::ship::REFUSED => format!("A hook stopped the commit: {}", visible(&line)),
            _ => reason,
        };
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
        self.offline().then(|| format!("{name} is not connected"))
    }

    fn read(&mut self, view: View, look: Look, now: Instant) {
        self.read_as(view, look, None, now);
    }

    /// The same, where a computer from before 0.17 can be asked by a
    /// Terminal in that folder.
    fn read_as(&mut self, view: View, look: Look, terminal: Option<(u32, String)>, now: Instant) {
        self.clock.asked(look, now);
        if look == Look::There {
            self.asked = self.here.as_ref().map(State::place);
        }
        let (tx, answer) = mpsc::channel();
        let (connection, id, waker) = (self.connection.clone(), self.id.clone(), view.waker());
        // The id of an older computer's workspace is this window's own.
        let before = self.older || !projects::valid_id(&id);
        let reading = std::thread::Builder::new().name("shipping".into()).spawn(move || {
            let told = if before { Err(projects::UNKNOWN.into()) } else { ask(&connection, &id, look) };
            let answer = match told {
                Ok(state) => Ok(Answer { state, older: false }),
                Err(reason) if reason == projects::UNKNOWN => match terminal {
                    Some((terminal, folder)) => ask_older(&connection, terminal, &folder).map(|state| Answer { state, older: true }),
                    None => Err(UPDATE.into()),
                },
                Err(reason) => Err(reason),
            };
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        });
        self.readings[look as usize] = reading.is_ok().then_some(answer);
    }

    /// Does something with this workspace beside the window. A step on its
    /// way is followed to its end: nothing takes the place of its answer.
    fn run(&mut self, view: View, what: Option<Doing>, work: impl FnOnce(&Connection, &str) -> Done + Send + 'static) {
        if self.doing().is_some() {
            return;
        }
        let (tx, answer) = mpsc::channel();
        let (connection, id, waker) = (self.connection.clone(), self.id.clone(), view.waker());
        let running = std::thread::Builder::new().name("shipping".into()).spawn(move || {
            if tx.send(work(&connection, &id)).is_ok() {
                waker.wake();
            }
        });
        match running {
            Ok(_) => {
                // Stage returns its own view of the index. A read already in
                // flight can show the new group while Stage is still busy,
                // or put the old group back after the answer.
                if matches!(what, Some(Doing::Stage)) {
                    self.readings[Look::Here as usize] = None;
                }
                self.job = Some(Job { what, answer, round: false });
            }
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
        let (what, round) = self.job.take().map_or((None, false), |job| (job.what, job.round));
        if round {
            self.ended = Some(match &done {
                Done::Made(_) | Done::Said(..) => Ended::Went,
                Done::Failed(reason) if [LOST, projects::CHECK].contains(&reason.as_str()) => Ended::Unknown,
                _ => Ended::Stopped,
            });
        }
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
            Done::Staged(state) => match state {
                Some(state) => self.take(Look::Here, Ok(Answer { state: *state, older: false })),
                None => self.clock.again(Look::Here),
            },
            Done::Committed(push, state) => self.committed(*push, state, what),
            Done::Stashes(list) => self.stashes = Some(list),
            Done::Commits(list, more) => {
                self.paged.extend(list);
                self.paged_more = Some(more);
            }
            Done::Failed(reason) => {
                self.stopped(what);
                // What there is to look at says first what it is about.
                let bare = what == Some(Doing::Push) && reason.starts_with("Check ");
                self.fail(if bare { format!("The push did not go. {reason}") } else { reason });
                self.clock.again(Look::Here);
            }
            Done::Refused(reason, said) => {
                self.stopped(what);
                self.refuse(reason, said);
                self.clock.again(Look::Here);
            }
        }
        true
    }

    /// A step did not go: nothing that was to follow it does.
    fn stopped(&mut self, what: Option<Doing>) {
        self.plan = None;
        if matches!(what, Some(Doing::Commit | Doing::Amend | Doing::Push)) {
            self.open_after = false;
        }
    }

    /// A commit went, and the push after it did not, or asks first: the
    /// message goes with its commit, and only the push is left to do.
    fn committed(&mut self, push: Done, state: Option<Box<State>>, what: Option<Doing>) {
        let (opens, told) = (std::mem::take(&mut self.open_after), state.is_some());
        self.made(state, None, what);
        self.pushed = false;
        match push {
            // Its pull request opens once the push has gone.
            Done::Plan(plan) => (self.plan, self.open_after) = (Some(plan), opens),
            Done::Failed(reason) | Done::Refused(reason, _) => {
                let words = format!("Committed, but the push did not go. {reason}");
                // Where the commit left the branch was not told: said until
                // it moves from where it is found.
                if told { self.fail(words) } else { self.notice = Some((words, None)) }
            }
            _ => {}
        }
    }

    /// A step went through, and what it left is shown. What was written goes
    /// with its commit and with no other step; what was put by for an amend
    /// is there again after it, and an amend stays open while its commit is
    /// the last (`settle` looks).
    fn made(&mut self, state: Option<Box<State>>, words: Option<String>, what: Option<Doing>) {
        let goes = matches!(what, Some(Doing::Commit | Doing::Amend));
        match &mut self.form {
            Some(form) if form.amend && !goes => (form.problem, form.refused) = (None, None),
            _ => {
                let written = self.form.take().filter(|_| !goes).and_then(Form::draft);
                self.draft = written.or_else(|| self.draft.take());
            }
        }
        if goes {
            self.keep_words();
            self.leaves_none = Some(self.looks);
        }
        (self.plan, self.trouble, self.refused) = (None, None, None);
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
        // Another branch, or a commit made: the commits read with Show more
        // are read again with the next.
        if matches!(what, Some(Doing::Commit | Doing::Amend | Doing::Switch | Doing::Revert | Doing::Checkout | Doing::Pull | Doing::Update | Doing::Pick)) {
            (self.paged, self.paged_more) = (Vec::new(), None);
        }
        // Asked for with the commit, whose push may have asked first.
        if matches!(what, Some(Doing::Commit | Doing::Push)) && std::mem::take(&mut self.open_after) {
            self.opening = true;
        }
    }

    /// Files, or a change of one, into the index or out of it: now, or
    /// after the step on its way where that leaves the files where they
    /// are, so that ticks pressed one after the other all count.
    fn index(&mut self, view: View, what: Indexing) {
        if self.offline() {
            return;
        }
        match self.doing() {
            None => {}
            Some(Doing::Stage | Doing::Commit | Doing::Amend | Doing::Push) => return self.stages.push_back(what),
            Some(_) => return,
        }
        (self.trouble, self.refused, self.notice) = (None, None, None);
        self.run(view, Some(Doing::Stage), move |connection, id| match what {
            Indexing::Files(verb, paths) => onward::stage(connection, id, verb, &paths),
            Indexing::Change { path, shown, out, loose } => onward::index_change(connection, id, &path, &shown, out, loose),
        });
    }

    /// The next of those that waited for a step.
    fn index_next(&mut self, view: View) {
        if self.doing().is_none()
            && let Some(what) = self.stages.pop_front()
        {
            self.index(view, what);
        }
    }

    /// Commits what is staged. A message left empty is written by the
    /// agent first, and the commit goes once it is: whether that is so. On
    /// the default branch with the tick on, a branch is made first.
    fn commit(&mut self, view: View, push_too: bool, open_after: bool) -> bool {
        if self.offline() || self.doing().is_some() {
            return false;
        }
        let branch = self.state.as_ref().filter(|state| !self.amends() && state.on_default_branch() && self.branch_first()).map(|state| self.new_branch(state));
        let (Some(form), Some(state)) = (&mut self.form, &self.state) else { return false };
        if !form.ready(&state.files) {
            return false;
        }
        (form.problem, form.refused) = (None, None);
        let message = form.text.field.value.trim().to_owned();
        let amend = form.amend;
        if message.is_empty() {
            if amend {
                form.problem = Some("Write the message of the last commit.".into());
                return false;
            }
            (self.commit_written, self.commit_push, self.open_after) = (true, push_too, open_after);
            self.writes_amend = false;
            return true;
        }
        let files = if amend { form.named(&state.files) } else { Vec::new() };
        let place = (state.branch.clone(), state.head.clone());
        // What is staged is what the panel shows as it is now: the commit
        // reads its preview at the press (the branch and its head still
        // checked). An amend's question showed a preview: its key goes.
        let key = if amend { form.preview.as_ref().map(|preview| preview.key.clone()) } else { None };
        let push_too = push_too || form.push;
        let doing = if amend { Doing::Amend } else { Doing::Commit };
        (self.open_after, self.pushed) = (open_after, push_too);
        // A repository's own hooks run at a commit: allowed at the press,
        // they are allowed first, in the same step.
        let allow = self.allowing.take();
        self.run(view, Some(doing), move |connection, id| {
            if let Some(hash) = allow
                && let Done::Failed(reason) = onward::allow_programs(connection, id, &hash)
            {
                return Done::Failed(reason);
            }
            commit(connection, id, key, &place, &message, &files, amend, push_too, branch.as_deref())
        });
        false
    }

    /// Whether an amend is open, which comes before the next commit: under
    /// it that is said then.
    fn waits_for_amend(&mut self) -> bool {
        let Some(form) = self.form.as_mut().filter(|form| form.amend) else { return false };
        form.problem = Some("Finish or cancel the amend first.".into());
        true
    }

    /// The message of a commit in several takes the field. What was typed
    /// there for this one alone waits until that has gone, also where the
    /// message is empty and the agent writes one.
    fn give_words(&mut self, words: &str) {
        let given = (!words.is_empty()).then(|| Editor::commit(words.to_owned()));
        let before = match &mut self.form {
            // What Moonship proposes there is nobody's.
            Some(form) if !form.amend && given.is_none() && form.words().is_none() => None,
            Some(form) if !form.amend => form.put(given),
            // It waits under an amend, or for the field to come.
            _ => std::mem::replace(&mut self.draft, given),
        };
        // One that was given before is not of this one alone either.
        let last = self.given.replace(words.to_owned());
        self.own.extend(before.filter(|text| last.as_deref() != Some(text.field.value.trim())));
    }

    /// The message of a commit in several has gone, or is in the field of
    /// another. What was written here since stays.
    fn clear_of(&mut self, words: &str) {
        let text = self.form.as_ref().filter(|form| !form.amend).map(|form| &form.text).or(self.draft.as_ref());
        if text.is_some_and(|text| text.field.value.trim() == words) {
            self.own_again();
        }
    }

    /// What was typed for this one alone takes the field again.
    fn own_again(&mut self) {
        self.given = None;
        let own = self.own.pop();
        match &mut self.form {
            Some(form) if !form.amend => _ = form.put(own),
            _ => self.draft = own,
        }
    }

    /// What the field opens with. It stays empty for the agent that writes.
    fn next_words(&mut self) -> Option<Editor> {
        if self.draft.is_none() && !self.commit_written {
            self.own_again();
        }
        self.draft.take()
    }

    /// What a discard kept comes back.
    fn undo_discard(&mut self, view: View) {
        if self.offline() || self.doing().is_some() {
            return;
        }
        if let Some(undo) = self.undo.take() {
            self.notice = None;
            self.run(view, Some(Doing::Restore), move |connection, id| onward::restore(connection, id, &undo.stash));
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

/// Return alone, as it presses a button.
fn returns(key: &Key) -> bool {
    let held = modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND;
    matches!(key.code, 0x24 | 0x4c) && key.modifiers & held == 0 && !key.composing
}

/// What is asked before one file of a conflict is settled: the question, a
/// line and whether it tells of something lost, and what the yes is called.
/// Nothing where Undo brings all of it back.
fn asked_first(state: &State, paused: &state::Paused, path: &str, how: &str) -> Option<(String, (bool, String), &'static str)> {
    let file = visible(path.rsplit('/').next().unwrap_or(path));
    match how {
        "undo" if paused.conflicts.iter().any(|open| open == path) => Some((
            format!("Undo the resolution of “{file}”?"),
            (true, "Git’s markers come back, and what was written in it to resolve the conflict is lost.".into()),
            "Undo Resolution",
        )),
        "keep" => {
            let kind = paused.kind(path);
            let both = kind.has(false) && kind.has(true);
            let told = paused.marked.as_ref().map(|marked| marked.iter().any(|file| file == path));
            // A computer that does not tell the markers tells the lines: a
            // file it has none of is as our side had it, or is no text.
            let lines = state.files.iter().find(|row| row.path == path).and_then(|row| row.lines).is_some_and(|lines| lines != (0, 0));
            if told.unwrap_or(both && lines) {
                Some((format!("“{file}” still has Git’s markers. Mark it as resolved?"), (true, "The markers are committed as they are.".into()), "Mark Resolved"))
            } else {
                let asks = both || told.is_none() && !kind.deleted();
                asks.then(|| (format!("Mark “{file}” as resolved?"), (false, "It goes in as it is in the folder.".into()), "Mark Resolved"))
            }
        }
        _ => None,
    }
}

/// The repository's own programs in plain words, each with when Git runs
/// it, and Git's own keys in the block under them: the question of
/// Details… on the banner, whose yes allows them.
fn details(work: &Work, programs: &state::Programs, name: Option<&str>) -> Asking {
    let whose = name.unwrap_or("this project");
    let mut lines = vec![(false, format!("These programs come with the repository. Git runs them at the moments below. Moonship runs none of them until you allow them for {whose}; reading your changes never needs them."))];
    for program in &programs.list {
        let (what, when) = scene::plain(program);
        let was = match &program.was {
            Some(was) if was.is_empty() => " New since you allowed them.",
            Some(_) => " Changed since you allowed them.",
            None => "",
        };
        lines.push((false, format!("{what}. {when}{was}")));
    }
    for gone in &programs.gone {
        lines.push((false, format!("No longer set: {}.", visible(gone))));
    }
    lines.push((false, "What you pull can change them. Moonship asks again when they change.".into()));
    let block = programs.list.iter().map(|program| if program.hook { format!("hook {}", program.key) } else { format!("{} = {}", program.key, program.value) }).collect();
    Asking {
        connection: work.connection.clone(),
        id: work.id.clone(),
        what: Asked::Allow { hash: programs.hash.clone() },
        title: format!("Git hooks and helpers of {whose}"),
        lines,
        block,
        accept: name.map_or_else(|| "Allow for This Project".into(), |name| format!("Allow for {name}")),
        check: None,
        key: String::new(),
    }
}
/// Whether a computer refused a step for the repository's own programs that
/// were not allowed: the words `UNALLOWED` and `unallowed` begin with.
fn programs_refusal(reason: &str) -> bool {
    ["This repository’s own Git settings run programs", "This repository’s own Git hooks run programs", "This repository’s own Git settings and hooks run programs"].iter().any(|start| reason.starts_with(start))
}

/// What an older computer's answer to a step of 0.31 is shown as.
const OLDER_STEP: &str = "Update Moonship on that computer to do this here.";

fn ask(connection: &Connection, id: &str, look: Look) -> Result<State, String> {
    let args = ["ship", id, "--refresh"];
    let body = request(connection, if look == Look::There { &args } else { &args[..2] })?;
    State::parse(&body, id).ok_or_else(|| UPDATE.into())
}

fn ask_older(connection: &Connection, terminal: u32, folder: &str) -> Result<State, String> {
    let stream = connection.stream(false).map_err(|_| connection.unreachable())?;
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
fn commit(connection: &Connection, id: &str, key: Option<String>, place: &(String, String), message: &str, files: &[String], amend: bool, push_too: bool, branch: Option<&str>) -> Done {
    let verb = if amend { "amend" } else { "commit" };
    let confirm = |key: &str| {
        let mut args = vec![verb, id, key, message];
        // An amend names its files always: none is its message alone.
        if !files.is_empty() || amend {
            args.push("--");
            args.extend(files.iter().map(String::as_str));
        } else if let Some(branch) = branch {
            // Since 0.31: on a branch made first. An older computer does
            // not know it, and says so: nothing is committed then.
            args.extend(["--branch", branch]);
        }
        request(connection, &args).map_err(|reason| if reason == projects::UNKNOWN { OLDER_STEP.into() } else { reason })
    };
    let then = |connection: &Connection| {
        if !push_too {
            return made(connection, id);
        }
        match push(connection, id, None) {
            done @ Done::Made(_) => done,
            // The commit went all the same.
            done => Done::Committed(Box::new(done), ask(connection, id, Look::Here).ok().map(Box::new)),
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
    /// what that is called; none is all that is not committed. `of` is the
    /// repository, by its id.
    Show { of: String, what: Option<Shown>, name: String },
    /// A file itself, in the editor: one that is or was in conflict, of a
    /// repository.
    File(String, String),
    /// The card for a pull request.
    Open,
    Delete,
    /// Under the button: the other steps.
    Menu(Steps, Rect),
    /// On a file of a repository, and whether that is gone.
    About(String, String, bool),
    /// The ways to settle a file in conflict, under the button of its row.
    Resolve(String, String, Rect),
    /// Which repositories the project has, in Settings.
    Settings,
    /// The Moonship on its computer, to this window's.
    Update,
    /// The page of the workspace's pull request: its number and address.
    Page(u64, String),
    /// The agent is to write the message, or to stop.
    Write,
    /// A question before a step that throws away or rewrites.
    Ask(Asking),
    /// Words for the agent of the workspace, after the id of the repository
    /// they are about.
    Hand(String, String),
    /// Since 0.31: a commit's menu with the repository's address on GitHub.
    Commit(state::Commit, Option<String>, Option<Rect>),
}

/// The steps under the button's arrow.
pub struct Steps {
    /// The repository they are for, by its id, and by its name where the row
    /// has several.
    pub of: String,
    pub name: Option<String>,
    /// Each with what it is called and what it says dim beside that; none is
    /// a rule between groups.
    pub list: Vec<Option<(Step, String, String)>>,
    /// The steps for several repositories at once.
    pub all: Vec<All>,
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
    /// One file of a conflict: `keep`, or `undo` of one resolved by hand.
    Settle { path: String, how: &'static str },
    /// Since 0.31. A commit runs the repository's own programs, allowed by
    /// their fingerprint at the press: and pushed, and the pull request's
    /// form opened after, where it was asked so.
    AllowCommit { hash: String, push: bool, open: bool },
    /// The repository's own programs, in plain words: Allow.
    Allow { hash: String },
    /// What a hook printed when it stopped the commit: the agent is asked.
    Output,
    Revert { hash: String },
    Checkout { hash: String },
    Pick { hash: String, branch: String },
    Stash { message: String },
    DropStash { hash: String },
    /// A repository on GitHub, private where the box is ticked.
    Publish { name: String },
    Init,
}

/// What a menu of the panel's was chosen for (0.31): a commit's menu, a
/// file's, the stash's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Revert { hash: String, subject: String },
    /// Onto which branch: the branches are read first.
    ChooseOnto { hash: String, subject: String },
    Onto { hash: String, subject: String, branch: String },
    CheckOut { hash: String, subject: String },
    /// The commit's changes, as a diff.
    Show { key: [u8; 32], subject: String },
    /// The agent of the workspace explains it.
    Explain { hash: String, subject: String },
    Stage(Vec<String>),
    Unstage(Vec<String>),
    Stash,
    Apply { hash: String, message: String },
    Drop { hash: String, message: String },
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

impl Pill {
    /// What Git waits on, in a word, and which color of a status that has
    /// wherever it is said: files in conflict, else what it does.
    pub fn waits(self) -> Option<(String, usize)> {
        match self {
            Pill::Held(0, doing) => Some((doing.to_owned(), 2)),
            Pill::Held(1, _) => Some(("1 conflict".to_owned(), 4)),
            Pill::Held(count, _) => Some((format!("{count} conflicts"), 4)),
            Pill::Lines(..) | Pill::Files(_) => None,
        }
    }
}

#[derive(Default)]
pub struct Shipping {
    /// The one in front comes first, if there is one: of a row with several
    /// repositories the chosen one.
    works: Vec<Work>,
    several: Vec<Several>,
    // Key events can arrive after a focus move but before the new frame.
    drawn: std::cell::RefCell<Option<(Connection, String)>>,
    /// Whose name the button showed last.
    named: std::cell::RefCell<Option<Named>>,
    front: bool,
    /// Whether keys go to the message.
    keys: bool,
    /// What was done last was done in the panel: Return goes on with a
    /// paused operation then.
    pressed: bool,
    /// The Return that is held down was the panel's.
    took_return: bool,
    hover: Option<On>,
    held: Option<On>,
    /// When the next wake was asked for.
    alarm: Option<Instant>,
    /// Whether the window had the keys at the last look.
    active: bool,
    /// The list of branches to switch to, while it is open.
    switcher: Option<Switcher>,
    /// A question of the panel is open in the window: nothing is fetched
    /// under it.
    asking: bool,
    /// The commit that waits for what is being said into its message.
    after_said: Option<said::After>,
}

/// The work with Git of what goes to another window: what is written for a
/// commit or a pull request, what was read, and a step on its way; and of a
/// row with several repositories what is chosen and open there. The one that
/// was in front is first.
#[derive(Default)]
pub struct Part {
    works: Vec<Work>,
    several: Vec<Several>,
    front: bool,
    keys: bool,
    switcher: Option<Switcher>,
}

impl Shipping {
    /// Takes out what goes to another window. The message in front has the
    /// keys there where it has them here, which the window knows.
    pub fn part(&mut self, connection: &Connection, goes: &Goes, keys: bool) -> Part {
        let of = |work: &Work| work.connection.same(connection) && goes.workspace(&work.row);
        let front = self.work().is_some_and(of);
        let mut part = Part { front, ..Part::default() };
        if front {
            (part.keys, part.switcher) = (keys, self.switcher.take());
            self.step_back();
        }
        part.works = self.works.extract_if(.., |work| of(work)).collect();
        part.several = self.several.extract_if(.., |several| several.goes(connection, goes)).collect();
        part
    }

    /// Puts it in; `here` where what was in front of it is what this window
    /// shows.
    pub fn join(&mut self, part: Part, here: bool) {
        let Part { works, several, front, keys, switcher } = part;
        let comes = |own: &Work| works.iter().any(|work| work.row == own.row && work.connection.same(&own.connection));
        if here && front || self.work().is_some_and(comes) {
            self.step_back();
        }
        self.works.retain(|own| !comes(own));
        if here && front {
            (self.front, self.keys, self.switcher) = (true, keys, switcher);
        }
        let at = usize::from(self.front && !(here && front));
        self.works.splice(at..at, works);
        self.several.retain(|own| !several.iter().any(|comes| comes.is_of(own)));
        self.several.extend(several);
        self.keep_rows();
    }

    /// Nothing is in front any more.
    fn step_back(&mut self) {
        self.drawn.take();
        if let Some(work) = self.work_mut() {
            work.clock.leave();
        }
        (self.front, self.keys, self.pressed, self.took_return, self.hover, self.held) = (false, false, false, false, None, None);
    }

    fn shown_front(&self) -> bool {
        self.work().is_some_and(|work| self.drawn.borrow().as_ref()
            .is_some_and(|(connection, id)| connection.same(&work.connection) && *id == work.id))
    }

    fn work(&self) -> Option<&Work> {
        self.works.first().filter(|_| self.front)
    }

    fn work_mut(&mut self) -> Option<&mut Work> {
        self.works.first_mut().filter(|_| self.front)
    }

    /// Those of the row in front, the chosen one first.
    fn of_row(&mut self) -> impl Iterator<Item = &mut Work> {
        let row = self.work().map(|work| (work.connection.clone(), work.row.clone()));
        self.works.iter_mut().filter(move |work| row.as_ref().is_some_and(|(connection, row)| work.row == *row && work.connection.same(connection)))
    }

    /// Whether the branch in front has a pull request, as far as it is read.
    pub fn has_pull(&self) -> bool {
        self.work().is_some_and(|work| work.pull().is_some())
    }

    /// Follows the workspace in front: takes what came in, and asks for
    /// what is due. Whether there is something else to show.
    pub fn tend(&mut self, view: View, front: Option<Front>, now: Instant) -> bool {
        let mut changed = false;
        let row = self.works.first().map(|work| (work.connection.clone(), work.row.clone()));
        for work in &mut self.works {
            let seen = row.as_ref().is_some_and(|(connection, row)| work.row == *row && work.connection.same(connection));
            changed |= work.poll(now) && seen;
            work.index_next(view);
        }
        changed |= self.go_on(view, now);
        // The branches came: the list to switch to opens with them.
        // Branches read for a cherry-pick: a menu of them, not the switch.
        if let Some(work) = self.works.first_mut().filter(|_| self.front)
            && work.picking.is_some()
            && let Some(branches) = work.branches.take()
        {
            let (hash, subject) = work.picking.take().unwrap_or_default();
            let names: Vec<String> = branches.local.into_iter().filter(|name| *name != branches.current).collect();
            work.onto = Some((hash, subject, names));
            changed = true;
        }
        if let Some(work) = self.works.first_mut().filter(|_| self.front)
            && let Some(branches) = work.branches.take()
        {
            let base = work.state.as_ref().map(|state| state.base.clone()).unwrap_or_default();
            let of = front.as_ref().and_then(|front| front.repositories.iter().find(|one| one.id == work.id));
            let home = of.map(|one| one.folder.clone()).unwrap_or_default();
            self.switcher = Some(Switcher::new(work.connection.clone(), work.id.clone(), branches, work.clock.working(), base, home));
            changed = true;
        }
        // What is written for a commit there is there again with the next way
        // to that computer.
        let gone = |work: &Work| work.connection.retired() && !front.as_ref().is_some_and(|front| front.connection.same(&work.connection));
        self.works.iter().filter(|work| gone(work)).for_each(Work::keep_words);
        self.works.retain(|work| !gone(work));
        self.alarm = self.alarm.filter(|at| *at > now);
        let Some(front) = front else {
            self.drawn.take();
            if std::mem::take(&mut self.front) && let Some(work) = self.works.first_mut() {
                work.clock.leave();
                changed = true;
            }
            return changed;
        };
        let (front, news) = self.aim(view, front, now);
        changed |= news;
        let here = self.work().is_some_and(|work| work.is(&front));
        if !here {
            // Another repository of the same row: what is written goes on
            // in its message.
            let beside = self.work().is_some_and(|work| work.beside(&front));
            if !beside {
                self.drawn.take();
                (self.keys, self.pressed) = (false, false);
                // A question not asked yet is of a workspace left: it would
                // come up out of place later.
                self.of_row().for_each(|work| work.question = None);
            }
            if let Some(work) = self.work_mut() {
                work.clock.leave();
            }
            let work = match self.works.iter().position(|work| work.is(&front)) {
                Some(at) => self.works.remove(at),
                None => Work::new(&front).with_kept_words(),
            };
            self.works.insert(0, work);
            self.keep_rows();
            (self.front, self.hover, self.held) = (true, None, None);
            changed = true;
            view.waker().wake_after(PATIENCE + Duration::from_millis(2));
        }
        let back = front.active && !std::mem::replace(&mut self.active, front.active);
        let work = &mut self.works[0];
        work.fetch_soon |= back || !here;
        let sight = Sight { checks: work.checks_run(), github: work.here.as_ref().is_some_and(|state| state.refresh), ..front.sight() };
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
                work.read_as(view, look, front.terminal.map(|terminal| (terminal, front.folder.clone())), now);
            }
        }
        changed |= work.wondering() != wondered;
        // Its remote is looked at only where somebody looks at the panel,
        // and never while a question about it is open.
        if front.panel && front.active && !self.asking && work.fetch_due(now) {
            work.fetch(view, now);
        }
        if let Some(rest) = work.clock.rest(now, |look| work.looking(look)) {
            self.wake_in(view, rest, now);
        }
        changed
    }

    /// A question that its preview came for, to ask now: of the workspace in
    /// front only.
    pub fn question(&mut self) -> Option<Asking> {
        self.of_row().find_map(|work| work.question.take())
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
                    return Some(self.answered(view, asking, false));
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
        self.keys && self.can_type()
    }

    /// The keys go somewhere else. What was written stays.
    pub fn let_go(&mut self) {
        self.keys = false;
    }

    /// Whether a message can be written there.
    pub fn can_type(&self) -> bool {
        self.work().is_some_and(|work| work.form.is_some())
    }

    /// The message has the keys, where one can be written; whether it has.
    pub fn take_keys(&mut self) -> bool {
        self.keys = self.can_type();
        self.keys
    }

    pub fn turns(&self) -> bool {
        self.work().is_some_and(Work::turns) || self.several().is_some_and(|several| self.at_work(several))
    }

    /// Keeps what was written for commits and pull requests and not used for
    /// the next window.
    pub fn keep_words(&self) {
        self.works.iter().for_each(Work::keep_words);
    }

    /// Whether a commit or a push is on its way anywhere, a commit also while
    /// an agent writes its message.
    pub fn busy(&self) -> bool {
        self.works.iter().any(|work| work.doing().is_some() || work.commit_written || work.commit_go) || self.several.iter().any(|several| several.at_it().is_some())
    }

    /// Where a pull request of a repository in front would go, and what was
    /// written for it before.
    pub fn request(&mut self, of: &str) -> Option<(Connection, String, Way, Option<Draft>)> {
        let work = self.work_of_mut(of).filter(|work| !work.offline())?;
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
                work.keep_words();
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

    /// For the diff in the card, of the repository with this id: whether
    /// there is something new to read.
    pub fn told(&self, of: &str) -> Told {
        let work = self.work_of(of);
        let state = work.and_then(|work| work.state.as_ref());
        let own = state.and_then(|state| state.commits.as_ref());
        Told { looks: work.map_or(0, |work| work.looks), branch: own.zip(state).map(|(own, state)| (own.key, state.since(own))) }
    }

    /// The workspace in front while a message is written for it: its
    /// computer and id, and the files the message is to tell of, none for
    /// what is staged.
    pub fn to_write(&self) -> Option<(Connection, String, Vec<String>)> {
        let work = self.work()?;
        let form = work.form.as_ref()?;
        // What is staged, exactly as it is staged: no file named. An amend
        // names its files.
        let files = if form.amend { form.named(&work.state.as_ref()?.files) } else { Vec::new() };
        Some((work.connection.clone(), work.id.clone(), files))
    }

    /// Why the agent has nothing to write about yet, if so.
    pub fn why_not_write(&self) -> Option<&'static str> {
        let work = self.work()?;
        let (form, state) = (work.form.as_ref()?, work.state.as_ref()?);
        if form.count(&state.files) == 0 {
            Some("Stage the files it is to tell of.")
        } else if form.text.begun() {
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
        let (goes, amend) = (std::mem::take(&mut work.commit_written), work.writes_amend);
        let Some(form) = work.form.as_mut().filter(|form| form.amend == amend) else {
            // Put away meanwhile, or an amend is written in its place: it is
            // there again with the message's field.
            if let (Ok(message), None, false) = (written, &work.draft, amend) {
                work.draft = Some(Editor::commit(message));
            }
            return;
        };
        match written {
            Ok(message) => {
                // A commit pressed with the message left empty goes now:
                // `tend` takes it, with the window at hand.
                work.commit_go = goes && !message.trim().is_empty();
                if let Some(given) = work.given.as_mut().filter(|given| given.is_empty()) {
                    *given = message.trim().to_owned();
                }
                form.text.becomes(Editor::commit(message));
                form.edited();
            }
            Err(reason) => {
                form.problem = Some(reason);
                if form.words().is_none() && work.given.is_some() {
                    work.own_again();
                }
            }
        }
    }

    /// What a diff of a repository in front can be of, in the order the
    /// chip at the top of a diff lists them: what is not committed, all of
    /// the branch as a reviewer sees it, and each of its commits, newest
    /// first. Another source is another row here, with a `Shown` that the
    /// review knows how to ask for (see `Changes::call`).
    pub fn sources(&self, of: &str) -> Vec<Source> {
        let Some(state) = self.work_of(of).and_then(|work| work.state.as_ref()) else { return Vec::new() };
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

    /// The GitHub repository of workspace `id` of a computer, as that one
    /// told it last, as far as it was in front lately.
    pub fn repo_of(&self, connection: &Connection, id: &str) -> Option<&str> {
        self.works.iter().find(|work| work.id == id && work.connection.same(connection))?.repo()
    }

    pub fn pill(&self) -> Option<Pill> {
        if let Some(several) = self.several() {
            return self.pill_of_all(several);
        }
        let state = self.work()?.state.as_ref()?;
        // A branch in the middle of a merge says so before what it changes.
        if let Some(paused) = &state.paused {
            return Some(Pill::Held(paused.unresolved.len(), paused.operation.doing()));
        }
        let state = Some(state).filter(|state| !state.files.is_empty())?;
        let told = state.complete && state.lines != (0, 0);
        Some(if told { Pill::Lines(state.lines.0, state.lines.1) } else { Pill::Files(state.files.len()) })
    }

    /// The workspace in front whose Git waits, and what its row says of it
    /// in which color.
    pub fn held(&self) -> Option<(String, String, usize)> {
        let (word, ink) = self.pill()?.waits()?;
        Some((self.work()?.row.clone(), word, ink))
    }

    /// The files of workspace `id` of `connection` changed where no pulse
    /// tells it (a chat's files taken back, 0.29): read again, as after a
    /// turn's end. One out of sight is read as it comes in front.
    pub fn files_changed(&mut self, connection: &Connection, id: &str) {
        if self.works.first().is_some_and(|work| self.front && work.connection.same(connection) && work.row == id) {
            self.of_row().for_each(|work| work.clock.again(Look::Here));
            self.look_at_all();
        }
    }

    pub fn refresh(&mut self) {
        if let Some(work) = self.work_mut() {
            work.trouble = None;
            work.clock.again(Look::Here);
            work.clock.again(Look::There);
        }
        self.look_at_all();
    }

    /// Takes a step: the window does the rest of it.
    pub fn take(&mut self, view: View, step: Step) -> Outcome {
        let drawn = matches!(step, Step::Commit | Step::CommitPush | Step::CommitPushOpen) || self.several().is_some();
        if drawn && !self.takes_press() || self.several().is_some_and(|several| several.at_it().is_some()) {
            view.request_frame();
            return Outcome::Stay;
        }
        if matches!(step, Step::Commit | Step::CommitPush | Step::CommitPushOpen) && self.said_first(|| said::After::Step(step)) {
            return Outcome::Stay;
        }
        self.forget_said();
        let of = self.chosen().unwrap_or_default().to_owned();
        let name = self.name_of(&of);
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
            // What is staged is committed at once: the message is always
            // open. A repository's own hooks are asked for at the press.
            Step::Commit | Step::CommitPush | Step::CommitPushOpen => {
                let (push, open) = (step != Step::Commit, step == Step::CommitPushOpen);
                if let Some(programs) = &state.programs {
                    let (hooks, names) = scene::banner_names(programs);
                    let what = if hooks { "hooks" } else { "programs" };
                    let named = if names.is_empty() { String::new() } else { format!(" ({})", names.join(", ")) };
                    let lines = vec![(false, format!("Committing here runs this repository’s own {what}{named}. They can run any program."))];
                    let mut asked = asking(Asked::AllowCommit { hash: programs.hash.clone(), push, open }, format!("Run this repository’s {what} for this commit?"), lines, "Allow and Commit");
                    let whose = name.as_deref().map_or_else(|| "of this project".to_owned(), |name| format!("in {name}"));
                    asked.lines.push((false, format!("Allowed, they run at each commit {whose} until you stop it in the panel.")));
                    return Outcome::Ask(asked);
                }
                self.commit(view, push, open)
            }
            Step::Amend => {
                if work.amends() {
                    return Outcome::Stay;
                }
                let draft = work.form.take().and_then(Form::draft);
                if draft.is_some() {
                    work.draft = draft;
                }
                (work.form, work.plan) = (Some(Form::amending(state.head.clone())), None);
                work.scroll = 0.;
                work.preview(view, true);
                self.keys = true;
                Outcome::Stay
            }
            Step::Stash => self.pick(view, &of, Pick::Stash),
            Step::Stashes => {
                work.run(view, Some(Doing::Reading), onward::stashes);
                Outcome::Stay
            }
            Step::Publish => {
                let name = work.folder_name();
                let mut asked = asking(
                    Asked::Publish { name: name.clone() },
                    format!("Publish {} to GitHub?", visible(&name)),
                    vec![(false, format!("GitHub makes a repository “{}” on your account, and {} is pushed to it. Its name can be changed on GitHub after.", visible(&name), visible(&state.branch)))],
                    "Publish",
                );
                asked.check = Some("Public: anyone can see it".into());
                asked.lines.push((false, "It is private, seen by you and those you invite, unless you tick Public.".into()));
                // What would go with it that looks like a key is named first.
                work.run(view, Some(Doing::Reading), move |connection, id| match request(connection, &["publish", id]) {
                    Ok(body) => {
                        let found: Vec<String> = projects_read(&body)
                            .and_then(|root| projects_array(&root, "secrets").map(|list| list.iter().filter_map(|path| path.as_str().map(visible)).collect()))
                            .unwrap_or_default();
                        if !found.is_empty() {
                            let shown = found.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
                            let more = if found.len() > 5 { format!(" and {} more", found.len() - 5) } else { String::new() };
                            asked.lines.insert(1, (true, format!("Its commits hold files that look like keys: {shown}{more}. They go to GitHub with it, and stay in its history.")));
                        }
                        Done::Ask(Box::new(asked))
                    }
                    Err(reason) if reason == projects::UNKNOWN => Done::Failed(OLDER_STEP.into()),
                    Err(reason) => Done::Failed(reason),
                });
                Outcome::Stay
            }
            Step::Init => Outcome::Ask(asking(
                Asked::Init,
                "Make this folder a Git repository?".into(),
                vec![
                    (false, "Git keeps each version of the files here from now on. The first commit holds them as they are.".into()),
                    (false, "Files the folder’s .gitignore names, and .env files, are left out of it.".into()),
                ],
                "Make Repository",
            )),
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
                let asking = asking(Asked::Abort, format!("Abort the {verb}?"), lines, &format!("Abort {}", state::titled(verb)));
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
                self.discard(view, &of, files)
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
    pub fn discard(&mut self, view: View, of: &str, files: Vec<String>) -> Outcome {
        self.turn_to(of, Instant::now());
        let Some(work) = self.work_of_mut(of).filter(|work| !work.offline() && work.doing().is_none()) else { return Outcome::Stay };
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
        // Without a project inside a repository, whose changes they are.
        let whole = work.whole.clone();
        let discarding = move |asking: Asking, body: &str| {
            onward::discarding(asking, body).map(|mut asking| {
                if let Some(name) = &whole {
                    asking.lines.push((false, format!("They are changes in {name}'s repository, also those made outside this folder, by you or its agents.")));
                }
                asking
            })
        };
        work.run(view, Some(Doing::Reading), move |connection, id| onward::asked(connection, id, "discard", asking, discarding));
        Outcome::Stay
    }

    /// What the menu of a changed file offers to discard: it, or the files
    /// ticked for a commit where it is one of several; and whether what was
    /// written goes with it.
    pub fn discards(&self, of: &str, path: &str) -> Option<(String, Vec<String>, bool)> {
        let work = self.work_of(of).filter(|work| !work.offline() && work.doing().is_none())?;
        let state = work.state.as_ref().filter(|state| state.onward && state.paused.is_none())?;
        let row = state.files.iter().find(|row| row.path == path)?;
        // Ticked, with others ticked: all of them, as they go into the commit.
        if let Some(form) = work.form.as_ref().filter(|form| row.staged && row.status != 'U' && form.count(&state.files) > 1) {
            return Some((format!("Discard Changes to {} Chosen Files…", form.count(&state.files)), form.named(&state.files), true));
        }
        // A deleted file comes back, as VS Code and Orca say it.
        let back = row.status == 'D';
        let title = if back { "Restore File…" } else { "Discard Changes…" };
        Some((title.into(), row.paths().map(str::to_owned).collect(), !back))
    }

    /// What the menu of a file in conflict offers: the ways its row offers
    /// (as Orca, VS Code and GitHub Desktop offer them), the file as it is,
    /// and what each side changed; of a settled file, the way back.
    pub fn resolutions(&self, of: &str, path: &str) -> Vec<(String, &'static str)> {
        let Some(work) = self.work_of(of).filter(|work| !work.offline() && work.doing().is_none()) else { return Vec::new() };
        let Some(state) = work.state.as_ref().filter(|state| state.onward) else { return Vec::new() };
        let Some(paused) = &state.paused else { return Vec::new() };
        if paused.settled(path).is_some_and(|settled| settled.undo) {
            return vec![("Undo Resolution".into(), "undo")];
        }
        // One resolved by hand is still in conflict for Git: where its
        // computer cannot undo that, a side can still be taken.
        if !paused.conflicts.iter().any(|file| file == path) {
            return Vec::new();
        }
        let kind = paused.kind(path);
        let mut offers = scene::takes(state, paused, path);
        if kind.has(false) && kind.has(true) {
            if paused.unresolved.iter().any(|file| file == path) {
                offers.push(("Mark Resolved".into(), "keep"));
            }
            for (name, theirs) in scene::sides(state, paused) {
                offers.push((format!("Show What {name} Changed"), if theirs { "see-theirs" } else { "see-ours" }));
            }
        }
        offers
    }

    /// The ways to settle a file in conflict, as its row offers them.
    pub fn takes(&self, of: &str, path: &str) -> Vec<(String, &'static str)> {
        let Some(state) = self.work_of(of).filter(|work| !work.offline() && work.doing().is_none()).and_then(|work| work.state.as_ref()) else { return Vec::new() };
        state.paused.as_ref().filter(|paused| paused.conflicts.iter().any(|file| file == path)).map(|paused| scene::takes(state, paused, path)).unwrap_or_default()
    }

    /// What a press on a file's row opens, and whether Git has a diff of it;
    /// nothing of a file the panel does not list.
    pub fn row_of(&self, of: &str, path: &str) -> Option<(Opens, bool)> {
        let state = self.work_of(of)?.state.as_ref()?;
        let row = state.files.iter().find(|row| row.path == path)?;
        Some((state.opens(row), state.differs(row)))
    }

    /// Settles one file of a conflict at once: Undo puts it back as it was,
    /// hand edits too. Asked before are markers that would be committed, a
    /// picture that would go in as it is, and what Undo would lose of a file
    /// resolved by hand.
    pub fn settle(&mut self, view: View, of: &str, path: String, how: &'static str) -> Outcome {
        let Some(work) = self.work_of_mut(of).filter(|work| !work.offline() && work.doing().is_none()) else { return Outcome::Stay };
        let Some(state) = work.state.as_ref() else { return Outcome::Stay };
        let Some(paused) = state.paused.as_ref() else { return Outcome::Stay };
        if let Some(theirs) = match how {
            "see-ours" => Some(false),
            "see-theirs" => Some(true),
            _ => None,
        } {
            let name = scene::sides(state, paused).into_iter().find(|(_, side)| *side == theirs).map(|(name, _)| name).unwrap_or_default();
            return Outcome::Show { of: of.to_owned(), what: Some(Shown::Side(path, theirs)), name: format!("What {name} changed") };
        }
        let undo = how == "undo";
        if undo && !paused.settled(&path).is_some_and(|settled| settled.undo) || !undo && !paused.conflicts.contains(&path) {
            return Outcome::Stay;
        }
        let question = asked_first(state, paused, &path, how);
        // A row's menu lies over the window: what it settled was done here,
        // and Return goes on in the same one.
        self.pressed = true;
        self.turn_to(of, Instant::now());
        let Some(work) = self.work_of_mut(of) else { return Outcome::Stay };
        let Some((title, line, accept)) = question else {
            work.run(view, Some(if undo { Doing::Unsettle } else { Doing::Settle }), move |connection, id| onward::resolve(connection, id, how, &path));
            return Outcome::Stay;
        };
        let asking = Asking { connection: work.connection.clone(), id: work.id.clone(), what: Asked::Settle { path, how }, title, lines: vec![line], block: Vec::new(), accept: accept.into(), check: None, key: String::new() };
        work.run(view, Some(Doing::Reading), move |connection, id| onward::asked(connection, id, "resolve", asking, |asking, _| Ok(asking)));
        Outcome::Stay
    }

    /// Stages a file, or one change of it (0.31, the diff part's hook): the
    /// changes part gives the Core's step; until it is joined, the panel
    /// says so.
    pub fn stage(&mut self, view: View, staging: super::changes::Staging) -> Outcome {
        // As its tick in the panel, which chooses its repository.
        self.turn_to(&staging.workspace, Instant::now());
        let Some(work) = self.work_mut().filter(|work| work.id == staging.workspace) else { return Outcome::Stay };
        let path = staging.path;
        match staging.change {
            // The whole file, as the panel stages it: both names of one
            // that was renamed.
            None => {
                let row = work.state.as_ref().and_then(|state| state.files.iter().find(|row| row.path == path));
                let paths = row.map_or_else(|| vec![path], |row| row.paths().map(str::to_owned).collect());
                work.index(view, Indexing::Files(if staging.out { "unstage" } else { "stage" }, paths));
            }
            Some(shown) => work.index(view, Indexing::Change { path, shown, out: staging.out, loose: staging.loose }),
        }
        Outcome::Stay
    }

    /// How much of each file of a repository in front is staged (0.31, for
    /// the diff's Stage).
    pub fn staging(&self, of: &str) -> Vec<(String, super::changes::Staged)> {
        use super::changes::Staged;
        let Some(state) = self.work_of(of).and_then(|work| work.state.as_ref()) else { return Vec::new() };
        let of = |row: &state::Row| match (row.staged, row.unstaged) {
            (false, _) => Staged::Nothing,
            (true, true) => Staged::Part,
            (true, false) => Staged::Whole,
        };
        state.files.iter().map(|row| (row.path.clone(), of(row))).collect()
    }

    /// The person said yes: the step is taken, if the workspace it was asked
    /// for is still the one in front. `checked` is the box of the question.
    pub fn answered(&mut self, view: View, asking: Asking, checked: bool) -> Outcome {
        let can = |work: &&Work| work.connection.same(&asking.connection) && !work.offline() && work.doing().is_none();
        if self.work_of(&asking.id).filter(can).is_none() {
            return Outcome::Stay;
        }
        self.turn_to(&asking.id, Instant::now());
        let Some(work) = self.work_of_mut(&asking.id) else { return Outcome::Stay };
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
            Asked::Settle { path, how } => {
                let doing = if how == "undo" { Doing::Unsettle } else { Doing::Settle };
                work.run(view, Some(doing), move |connection, id| onward::confirm(connection, id, "resolve", &key, &[how, &path]));
                self.pressed = true;
            }
            Asked::AllowCommit { hash, push, open } => {
                work.allowing = Some(hash);
                // With no message, the agent writes it first.
                if self.names(&asking.id) {
                    return self.commit(view, push, open);
                }
            }
            Asked::Allow { hash } => {
                (work.notice, work.trouble, work.scroll) = (None, None, 0.);
                work.run(view, Some(Doing::Allow), move |connection, id| onward::allow_programs(connection, id, &hash));
            }
            Asked::Output => {}
            Asked::Revert { hash } => work.run(view, Some(Doing::Revert), move |connection, id| onward::step(connection, id, &["revert", id, &hash])),
            Asked::Checkout { hash } => work.run(view, Some(Doing::Checkout), move |connection, id| onward::step(connection, id, &["checkout", id, &hash])),
            Asked::Pick { hash, branch } => work.run(view, Some(Doing::Pick), move |connection, id| onward::step(connection, id, &["cherry-pick", id, &hash, &branch])),
            Asked::Stash { message } => work.run(view, Some(Doing::Stash), move |connection, id| onward::step(connection, id, &["stash", id, &message])),
            Asked::DropStash { hash } => work.run(view, Some(Doing::Stash), move |connection, id| onward::step(connection, id, &["stash-drop", id, &hash])),
            Asked::Publish { name } => {
                let how = if checked { "public" } else { "private" };
                work.run(view, Some(Doing::Publish), move |connection, id| onward::step(connection, id, &["publish", id, &name, how]));
            }
            Asked::Init => work.run(view, Some(Doing::Init), move |connection, id| onward::step(connection, id, &["init", id])),
        }
        Outcome::Stay
    }

    /// Whether the agent is to be asked to fix what a hook refused: the
    /// answer to Show output's question.
    pub fn output_words(&self, of: &str) -> Option<String> {
        let work = self.work_of(of)?;
        let state = work.state.as_ref()?;
        let said = work.form.as_ref().and_then(|form| form.refused.clone()).or_else(|| work.refused.clone())?;
        let message = work.form.as_ref().map(|form| form.text.field.value.clone());
        let files = work.form.as_ref().map(|form| form.named(&state.files)).unwrap_or_default();
        Some(onward::refusal_words(state, &said, message.as_deref(), &files))
    }

    /// The stash's entries, once read for "Show stashes".
    pub fn take_stashes(&mut self) -> Option<Vec<onward::Stash>> {
        self.work_mut()?.stashes.take()
    }

    /// Where the menu of the button's arrow opens.
    pub fn under_button(&self, look: &Seeing, theme: &Theme) -> Option<Rect> {
        let scene = self.scene(look, theme);
        scene.place(Action::More).or_else(|| scene.place(Action::Next))
    }

    /// Where the "…" of a commit is, for what its menu goes on to.
    pub fn commit_button(&self, look: &Seeing, theme: &Theme, hash: &str) -> Option<Rect> {
        let at = self.work()?.commits_shown().iter().position(|commit| commit.hash == hash)?;
        Some(scene::commit_dots(self.scene(look, theme).place(Action::Single(at))?, look.scale))
    }

    /// What the file menu stages: its paths, and whether they are staged
    /// whole already, so that it offers to take them out.
    pub fn staging_of(&self, of: &str, path: &str) -> Option<(Vec<String>, bool)> {
        let work = self.work_of(of).filter(|work| !work.offline() && work.doing().is_none())?;
        let state = work.state.as_ref().filter(|state| state.paused.is_none())?;
        let row = state.files.iter().find(|row| row.paths().any(|of| of == path))?;
        Some((row.paths().map(str::to_owned).collect(), row.staged && !row.unstaged))
    }

    /// The name in the list of a file with changes that are not committed,
    /// by that or by the one it had before; none where it has none, as far
    /// as its repository was read. Of one that was not read whole yet only
    /// whether it has any is known.
    pub fn changed(&self, of: &str, path: &str) -> Option<String> {
        match self.work_of(of).and_then(|work| work.state.as_ref()) {
            Some(state) => state.files.iter().find(|row| row.paths().any(|of| of == path)).map(|row| row.path.clone()),
            None => self.has_files(of).then(|| path.to_owned()),
        }
    }

    /// The branches a commit can be picked onto, once read: the commit's
    /// hash and subject, and the branches.
    pub fn take_onto(&mut self) -> Option<(String, String, Vec<String>)> {
        self.work_mut()?.onto.take()
    }

    /// The pull request's form is to open, for the repository with this id:
    /// a commit, its push and the form were asked for at once. It waits as
    /// long as another is open, for what is `written` on that.
    pub fn take_opening(&mut self, written: bool) -> Option<String> {
        let work = self.of_row().find(|work| work.opening && !written)?;
        work.opening = false;
        Some(work.id.clone())
    }

    /// How often the files in front were read, those of every repository
    /// there: with another number what is told of them is another too.
    pub fn looks(&self) -> u64 {
        match (self.several(), self.work()) {
            (Some(several), _) => several.looks + several.ones.iter().filter_map(|one| self.work_of(&one.of.id)).map(|work| work.looks).sum::<u64>(),
            (None, work) => work.map_or(0, |work| work.looks),
        }
    }

    /// A commit that waited for its message goes, now that it is written;
    /// a message that opened by itself reads its preview.
    pub fn go_on_writing(&mut self, view: View) {
        if let Some(work) = self.work_mut()
            && work.preview_due
            && work.job.is_none()
            && !work.offline()
        {
            work.preview_due = false;
            if work.form.as_ref().is_some_and(|form| !form.amend && form.preview.is_none()) {
                // Asked by itself: where it cannot be had, nothing is said.
                work.run(view, None, |connection, id| match request(connection, &["commit", id]).map(|body| Preview::parse(&body)) {
                    Ok(Some(preview)) => Done::Preview(preview),
                    _ => Done::Staged(None),
                });
            }
        }
        while let Some(at) = self.due() {
            let work = &mut self.works[at];
            work.commit_go = false;
            // An amend that was opened meanwhile is not what waited.
            if !work.amends() {
                let _ = work.commit(view, work.commit_push, work.open_after);
            }
        }
    }

    /// Where a commit has the words it waited for. It goes there wherever its
    /// person is by now, and after what was pressed there meanwhile; one in
    /// several repositories goes on by itself.
    fn due(&self) -> Option<usize> {
        self.works.iter().position(|work| {
            let round = |several: &Several| several.is(&work.connection, &work.row) && several.writes(&work.id);
            work.commit_go && (work.doing().is_none() || work.offline()) && !self.several.iter().any(round)
        })
    }

    /// A choice of one of the panel's menus.
    pub fn pick(&mut self, view: View, of: &str, pick: Pick) -> Outcome {
        if !matches!(pick, Pick::Show { .. } | Pick::Explain { .. }) {
            self.turn_to(of, Instant::now());
        }
        let pick = match (self.work_of_mut(of), pick) {
            (Some(work), Pick::Stage(paths)) => {
                work.index(view, Indexing::Files("stage", paths));
                return Outcome::Stay;
            }
            (Some(work), Pick::Unstage(paths)) => {
                work.index(view, Indexing::Files("unstage", paths));
                return Outcome::Stay;
            }
            (_, pick) => pick,
        };
        let Some(work) = self.work_of_mut(of).filter(|work| !work.offline() && work.doing().is_none()) else { return Outcome::Stay };
        (work.trouble, work.refused, work.notice) = (None, None, None);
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
        let branch = work.state.as_ref().map(|state| visible(&state.branch)).unwrap_or_default();
        match pick {
            Pick::Revert { hash, subject } => Outcome::Ask(asking(
                Asked::Revert { hash },
                "Revert this commit?".into(),
                vec![(false, format!("A new commit on {branch} takes back what “{}” changed. The commit itself stays in the history.", visible(&subject)))],
                "Revert",
            )),
            Pick::CheckOut { hash, subject } => Outcome::Ask(asking(
                Asked::Checkout { hash },
                "Check out this commit?".into(),
                vec![(false, format!("The folder shows the files as “{}” left them, on no branch. Switch Branch goes back to one.", visible(&subject)))],
                "Check Out",
            )),
            Pick::ChooseOnto { hash, subject } => {
                work.picking = Some((hash, subject));
                work.run(view, Some(Doing::Branches), onward::branches);
                Outcome::Stay
            }
            Pick::Onto { hash, subject, branch: onto } => Outcome::Ask(asking(
                Asked::Pick { hash, branch: onto.clone() },
                format!("Cherry-pick onto {}?", visible(&onto)),
                vec![(false, format!("“{}” is made again on top of {}. {branch} stays as it is.", visible(&subject), visible(&onto)))],
                "Cherry-Pick",
            )),
            Pick::Show { key, subject } => Outcome::Show { of: of.to_owned(), what: Some(Shown::Commit(key)), name: subject },
            Pick::Explain { hash, subject } => {
                let words = format!("Explain what commit {} (“{}”) on {branch} does and why, from its diff (git show {hash}). Change nothing.", &hash[..7.min(hash.len())], subject);
                Outcome::Hand(of.to_owned(), words)
            }
            Pick::Stage(_) | Pick::Unstage(_) => Outcome::Stay,
            Pick::Stash => {
                let state = work.state.as_ref();
                let written = work.form.as_ref().map(|form| form.text.field.value.lines().next().unwrap_or_default().trim().to_owned()).filter(|line| !line.is_empty());
                let message = written.unwrap_or_else(|| format!("Changes on {}", state.map(|state| state.branch.clone()).unwrap_or_default()));
                let count = state.map_or(0, |state| state.files.len());
                Outcome::Ask(asking(
                    Asked::Stash { message: message.clone() },
                    "Stash your changes?".into(),
                    vec![(false, format!("{} go to Git’s stash as “{}”, new ones too, and the folder is as the last commit left it. Show Stashes brings them back.", capital(&state::files(count)), visible(&message)))],
                    "Stash",
                ))
            }
            Pick::Apply { hash, message: _ } => {
                work.run(view, Some(Doing::Stash), move |connection, id| onward::step(connection, id, &["stash-apply", id, &hash]));
                Outcome::Stay
            }
            Pick::Drop { hash, message } => {
                let mut asked = asking(
                    Asked::DropStash { hash },
                    "Drop this stash?".into(),
                    vec![(true, format!("“{}” leaves the stash, and its changes with it.", visible(&message)))],
                    "Drop",
                );
                asked.lines.push((false, "Git keeps its commit for a while, where git fsck finds it.".into()));
                Outcome::Ask(asked)
            }
        }
    }

    /// Commits what is staged in the chosen one, where the button is that
    /// one's.
    fn commit(&mut self, view: View, push_too: bool, open_after: bool) -> Outcome {
        if !self.takes_press() {
            view.request_frame();
            return Outcome::Stay;
        }
        if self.said_first(|| said::After::Step(Step::Commit)) {
            return Outcome::Stay;
        }
        self.forget_said();
        if self.work_mut().is_some_and(|work| work.commit(view, push_too, open_after)) { Outcome::Write } else { Outcome::Stay }
    }

    /// Puts an amend away, or a push that asks first: the message for the
    /// next commit is there again at once.
    fn put_away(&mut self) {
        self.keys = false;
        if let Some(work) = self.work_mut().filter(|work| work.doing().is_none()) {
            (work.plan, work.open_after) = (None, false);
            work.put_away();
            work.settle();
        }
    }

    fn press(&mut self, view: View, on: On, scene: &Scene) -> Outcome {
        let rect = scene.place_of(on);
        match on.of {
            Some(at) => self.press_in(view, at, on, rect),
            None => self.press_at(view, on.action, rect),
        }
    }

    /// A press on something of the chosen repository, which stands at `rect`.
    fn press_at(&mut self, view: View, action: Action, rect: Option<Rect>) -> Outcome {
        match action {
            Action::Update => return Outcome::Update,
            Action::Settings => return Outcome::Settings,
            Action::Quiet => self.show_quiet(),
            _ => {}
        }
        let (of, name) = (self.chosen().unwrap_or_default().to_owned(), self.chosen().and_then(|id| self.name_of(id)));
        let all = if action == Action::More { self.for_all() } else { Vec::new() };
        let Some(work) = self.work_mut() else { return Outcome::Stay };
        let Some(state) = &work.state else { return Outcome::Stay };
        match action {
            // Of a repository's name, which is pressed as its own.
            Action::Update | Action::Settings | Action::Quiet | Action::Choose | Action::OpenAll => {}
            Action::Next if work.amends() => return self.commit(view, false, false),
            Action::Next => return work.primary().map_or(Outcome::Stay, |step| self.take(view, step)),
            Action::More => {
                let mut list: Vec<Option<(Step, String, String)>> = state.others(work.leaves).into_iter().map(|step| step.map(|step| (step, state.says(step), state.beside(step)))).collect();
                // Fetch after Pull, with when it looked last.
                if work.fetchable() {
                    let since = work.fetched.map(|at| Instant::now().duration_since(at).as_secs() / 60);
                    let age = match since {
                        None => "not fetched yet".to_owned(),
                        Some(0) => "just now".to_owned(),
                        Some(1) => "a minute ago".to_owned(),
                        Some(minutes) => format!("{minutes} minutes ago"),
                    };
                    let at = list.iter().position(|step| matches!(step, Some((Step::Pull, ..)))).map_or(list.len(), |at| at + 1);
                    list.insert(at, Some((Step::Fetch, state.says(Step::Fetch), age)));
                }
                return rect.map_or(Outcome::Stay, |rect| Outcome::Menu(Steps { of, name, list, all }, rect));
            }
            Action::Stage(at) | Action::Unstage(at) => {
                let Some(row) = state.files.get(at) else { return Outcome::Stay };
                let paths: Vec<String> = row.paths().map(str::to_owned).collect();
                let pick = if matches!(action, Action::Stage(_)) { Pick::Stage(paths) } else { Pick::Unstage(paths) };
                return self.pick(view, &of, pick);
            }
            Action::StageAll => return self.pick(view, &of, Pick::Stage(Vec::new())),
            Action::UnstageAll => return self.pick(view, &of, Pick::Unstage(Vec::new())),
            Action::BranchFirst => {
                let now = work.branch_first();
                work.branch_first = Some(!now);
            }
            Action::CommitMenu(at) => {
                let commit = work.commits_shown().get(at).cloned();
                return match (commit, rect) {
                    (Some(commit), Some(rect)) => Outcome::Commit(commit, work.web(), Some(rect)),
                    _ => Outcome::Stay,
                };
            }
            Action::ShowMore => {
                let skip = work.commits_shown().len();
                let base = state.commits.as_ref().filter(|own| !own.list.is_empty()).map(|_| state.base.clone()).unwrap_or_default();
                work.run(view, Some(Doing::Paging), move |connection, id| onward::log(connection, id, skip, &base));
            }
            Action::Details => {
                let Some(programs) = &state.programs else { return Outcome::Stay };
                return Outcome::Ask(details(work, programs, name.as_deref()));
            }
            Action::Output => {
                let said = work.form.as_ref().and_then(|form| form.refused.clone()).or_else(|| work.refused.clone());
                let Some(said) = said else { return Outcome::Stay };
                let lines: Vec<String> = said.lines().take(400).map(str::to_owned).collect();
                return Outcome::Ask(Asking {
                    connection: work.connection.clone(),
                    id: work.id.clone(),
                    what: Asked::Output,
                    title: "What the hook printed".into(),
                    lines: Vec::new(),
                    block: lines,
                    accept: "Ask the Agent to Fix It".into(),
                    check: None,
                    key: String::new(),
                });
            }
            Action::Init => return self.take(view, Step::Init),
            Action::Pull => return work.pull().map_or(Outcome::Stay, |pull| Outcome::Page(u64::from(pull.number), pull.url.clone())),
            Action::Message => {}
            Action::Write => {
                // To read first: a commit that waited for a message earlier
                // does not go with this one.
                work.commit_written = false;
                work.writes_amend = work.amends();
                return Outcome::Write;
            }
            Action::Cancel => self.put_away(),
            Action::Commit => return self.commit(view, false, false),
            Action::Push => {
                // Pressed while a tick goes in, it is there to be pressed
                // again.
                if work.doing().is_none()
                    && let Some(plan) = work.plan.take()
                {
                    work.run(view, Some(Doing::Push), |connection, id| push(connection, id, Some(plan.key)));
                    self.forget_said();
                }
            }
            Action::File(at) => return self.open_row(&of, at),
            Action::Take(at, how) => {
                let Some(row) = state.files.get(at) else { return Outcome::Stay };
                let path = row.path.clone();
                return self.settle(view, &of, path, how);
            }
            Action::Unsettle(at) => {
                let Some(row) = state.files.get(at) else { return Outcome::Stay };
                let path = row.path.clone();
                return self.settle(view, &of, path, "undo");
            }
            Action::Resolve(at) => {
                let (Some(row), Some(rect)) = (state.files.get(at), rect) else { return Outcome::Stay };
                return Outcome::Resolve(of, row.path.clone(), rect);
            }
            Action::Hand => {
                if let Some(paused) = &state.paused {
                    let words = onward::conflict_words(state, paused);
                    return Outcome::Hand(of, words);
                }
                let words = match &work.form {
                    Some(form) => form.refused.as_ref().map(|said| onward::refusal_words(state, said, Some(&form.text.field.value), &form.named(&state.files))),
                    None => work.refused.as_ref().map(|said| onward::refusal_words(state, said, None, &[])),
                };
                return words.map_or(Outcome::Stay, |words| Outcome::Hand(of, words));
            }
            Action::Continue => return self.take(view, Step::Continue),
            Action::Abort => return self.take(view, Step::Abort),
            Action::Undo => work.undo_discard(view),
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
            Action::Restore => {
                if let Some((stash, _)) = state.kept.clone().filter(|_| !work.offline() && work.doing().is_none()) {
                    work.notice = None;
                    work.run(view, Some(Doing::Restore), move |connection, id| onward::restore(connection, id, &stash));
                }
            }
            Action::Single(at) => {
                // The row can be from recent history before the branch list arrives.
                return work.commits_shown().get(at).map_or(Outcome::Stay, |commit| Outcome::Show { of, what: Some(Shown::Commit(commit.key)), name: commit.subject.clone() });
            }
            Action::Own => {
                let Some(own) = &state.commits else { return Outcome::Stay };
                return Outcome::Show { of, what: Some(Shown::Branch(own.key)), name: state.since(own) };
            }
        }
        Outcome::Stay
    }

    /// A press on a file's row: its diff, or the file. It chooses nothing.
    fn open_row(&self, of: &str, at: usize) -> Outcome {
        let state = self.work_of(of).and_then(|work| work.state.as_ref());
        let Some((state, row)) = state.and_then(|state| Some((state, state.files.get(at)?))) else { return Outcome::Stay };
        match state.opens(row) {
            Opens::Diff => Outcome::Show { of: of.to_owned(), what: Some(Shown::File(row.path.clone())), name: String::new() },
            Opens::File => Outcome::File(of.to_owned(), row.path.clone()),
            Opens::Nothing => Outcome::Stay,
        }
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
                    self.scroll_all(&scene, look.area, scroll.y, by);
                }
            }
            self.hover = None;
            view.request_frame();
            return Some(Outcome::Stay);
        }
        if matches!(event, Event::Left | Event::Focus(false) | Event::Resized { .. }) {
            if self.several().is_some() {
                let scene = self.scene(look, theme);
                self.let_place_go(&scene, look.area);
            }
            (self.hover, self.held) = (None, None);
            view.request_frame();
        }
        if let Event::Key(key) = event
            && key.kind == Some(KeyKind::Down)
            && returns(key)
            && let Some(outcome) = self.returned(view, key, look, theme)
        {
            return Some(outcome);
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
                    view.request_frame();
                    return Some(self.write(view, event, field, look.scale));
                }
            }
            _ => return None,
        }
        view.request_frame();
        Some(Outcome::Stay)
    }

    /// Return goes on with a paused operation once nothing is in conflict,
    /// after a press in the panel or a file settled from it. One that comes
    /// while that file is still on its way does nothing, and so does one held
    /// down: neither is for what is in front.
    fn returned(&mut self, view: View, key: &Key, look: &Seeing, theme: &Theme) -> Option<Outcome> {
        if key.repeat {
            return self.took_return.then_some(Outcome::Stay);
        }
        let work = self.work().filter(|work| self.pressed && work.state.as_ref().is_some_and(|state| state.paused.is_some()))?;
        let doing = work.doing().is_some();
        if !doing {
            self.scene(look, theme).place(Action::Continue)?;
        }
        self.took_return = true;
        Some(if doing { Outcome::Stay } else { self.take(view, Step::Continue) })
    }

    /// Return is the panel's only right after what was done in it: any other
    /// press, key or command, wherever it goes, ends that.
    pub fn follow(&mut self, event: &Event) {
        let ends = match event {
            Event::Mouse(mouse) => mouse.kind == MouseKind::Down,
            Event::Key(key) => key.kind == Some(KeyKind::Down) && !returns(key),
            Event::Command(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Focus(false) => true,
            _ => false,
        };
        self.pressed &= !ends;
        self.took_return &= !ends && !matches!(event, Event::Key(key) if !key.repeat);
    }

    /// The file a place in the list is about, with its repository's id and
    /// what a press on it opens.
    fn row(&self, on: On) -> Option<(&str, &state::Row, Opens)> {
        let (Action::File(at) | Action::Take(at, _) | Action::Resolve(at) | Action::Unsettle(at) | Action::Stage(at) | Action::Unstage(at)) = on.action else { return None };
        let work = match on.of {
            Some(of) => self.work_of(&self.several()?.ones.get(usize::from(of))?.of.id)?,
            None => self.work()?,
        };
        let state = work.state.as_ref()?;
        let row = state.files.get(at)?;
        Some((&work.id, row, state.opens(row)))
    }

    fn write(&mut self, view: View, event: &Event, field: Rect, scale: f64) -> Outcome {
        let Some(work) = self.work_mut() else { return Outcome::Stay };
        let files = work.state.as_ref().map(|state| state.files.as_slice()).unwrap_or_default();
        let Some(form) = work.form.as_mut() else { return Outcome::Stay };
        let (amend, ready) = (form.amend, form.ready(files));
        let before = form.text.field.value.clone();
        let fits = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => match Self::meant(key) {
                // Esc leaves the field: the message stays, always open;
                // an amend is put away.
                Some(Action::Cancel) if amend => {
                    self.put_away();
                    return Outcome::Stay;
                }
                Some(Action::Cancel) => {
                    self.keys = false;
                    return Outcome::Stay;
                }
                // As the button with these keys on it.
                Some(_) if amend => return self.commit(view, false, false),
                Some(_) if ready => return self.take(view, Step::Commit),
                Some(_) => return Outcome::Stay,
                None if !key.composing && matches!(key.code, 0x24 | 0x4c) => form.text.new_line(),
                // Out of a list and of code a Tab does nothing here.
                None if !key.composing && key.code == 0x30 => {
                    form.text.tab(key.modifiers & modifiers::SHIFT != 0);
                    true
                }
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
            form.problem = Some(MOST.into());
        }
        Outcome::Stay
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
        let second = mouse.second();
        match mouse.kind {
            MouseKind::Moved | MouseKind::Dragged => {
                let over = at.filter(|_| inside);
                if std::mem::replace(&mut self.hover, over) != over {
                    view.request_frame();
                }
                if scene.list.contains(mouse.x, mouse.y) {
                    self.keep_place(&scene, look.area, mouse.y, false);
                } else if self.let_place_go(&scene, look.area) {
                    view.request_frame();
                }
                if mouse.kind == MouseKind::Dragged {
                    return self.held.is_some().then_some(Outcome::Stay);
                }
                if !inside {
                    return None;
                }
                window::set_pointer(match over {
                    Some(On { action: Action::Message, .. }) => Pointer::Text,
                    Some(on @ On { action: Action::File(_), .. }) if self.row(on).is_some_and(|(_, _, opens)| opens == Opens::Nothing) => Pointer::Arrow,
                    Some(_) => Pointer::Link,
                    None => Pointer::Arrow,
                });
                let tip = over.and_then(|on| self.tip(on));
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
                // A commit's right-click is its "…" menu, where the pointer is.
                if let Some(Action::Single(at) | Action::CommitMenu(at)) = at.map(|on| on.action) {
                    let work = self.work()?;
                    let commit = work.commits_shown().get(at).cloned()?;
                    return Some(Outcome::Commit(commit, work.web(), None));
                }
                // One that is gone is nowhere to be opened.
                let row = at.and_then(|on| self.row(on));
                Some(row.map_or(Outcome::Stay, |(of, row, opens)| Outcome::About(of.to_owned(), row.path.clone(), row.status == 'D' || opens == Opens::Nothing)))
            }
            MouseKind::Down if mouse.button == 0 => {
                // Another repository's name just came on the button: a press
                // that was meant for the one before does nothing.
                let at = at.filter(|_| self.several().is_none() || self.takes_press() || scene.list.contains(mouse.x, mouse.y));
                (self.held, self.pressed) = (at, true);
                view.request_frame();
                // A menu opens on the press, as everywhere.
                if let Some(on @ On { action: Action::More | Action::Resolve(_) | Action::CommitMenu(_), .. }) = at {
                    self.held = None;
                    return Some(self.press(view, on, &scene));
                }
                Some(Outcome::Stay)
            }
            MouseKind::Up => {
                let held = self.held.take()?;
                view.request_frame();
                // The second click of a double click does nothing more but
                // to turn a tick back.
                let counts = mouse.clicks <= 1 || matches!(held.action, Action::Stage(_) | Action::Unstage(_));
                let goes = at == Some(held) && counts;
                if goes && scene.list.contains(mouse.x, mouse.y) {
                    self.keep_place(&scene, look.area, mouse.y, true);
                }
                let pointed = self.hover.is_some();
                let outcome = if goes { self.press(view, held, &scene) } else { Outcome::Stay };
                // The rows moved round the pointer. A press before it moved
                // brings up nothing that the next one would land on.
                if goes && pointed && self.several().is_some() {
                    self.hover = self.scene(look, theme).at(mouse.x, mouse.y);
                }
                // What opened in the middle has the keys.
                self.pressed &= matches!(outcome, Outcome::Stay | Outcome::Ask(_));
                Some(outcome)
            }
            _ => inside.then_some(Outcome::Stay),
        }
    }

    /// Draws it, and tells where the caret is.
    pub fn draw(&self, look: &Seeing, theme: &Theme, marks: &mut Vec<super::renderer::Mark<'_>>) -> Option<Rect> {
        let scene = self.scene(look, theme);
        marks.extend(scene.marks);
        self.note_name();
        self.drawn.replace(self.work().map(|work| (work.connection.clone(), work.id.clone())));
        scene.caret
    }

    pub fn describe(&self, look: &Seeing, theme: &Theme) -> String {
        self.scene(look, theme).words
    }
}
