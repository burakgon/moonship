//! A launch reply names the terminal. The layout and screen arrive separately.
//! Before all three agree, input may go to neither the previous terminal nor an
//! intervening one. Never move it across a connection interruption.
use super::*;
use crate::app::{
    card::{self, Paint},
    icons::Icon,
    projects,
    said::Place,
    sidebar::Goes,
};
use super::handing::{self, Words};
use crate::asleep;
use pane::Input;

mod steps;

const INPUT_WAIT: Duration = Duration::from_secs(3);
const OPEN_WAIT: Duration = Duration::from_secs(15);
/// A workspace takes longer: its branch is fetched and its files are written
/// first.
const START_WAIT: Duration = Duration::from_secs(180);
const START_INPUT_WAIT: Duration = Duration::from_secs(20);
const TIMED_OUT: &str = "Timed out · check terminal before retrying";
/// An agent that sleeps has a minute to come back, and those that were asked
/// before it wake first. `MOONSHIP_WAKE_WAIT_MS` gives it, so that a test need
/// not wait two minutes.
fn wake_wait() -> Duration {
    std::env::var("MOONSHIP_WAKE_WAIT_MS").ok().and_then(|ms| ms.parse().ok()).map_or(Duration::from_secs(120), Duration::from_millis)
}
/// How long its field stands before they go in.
const FIELD_STAYS: Duration = Duration::from_millis(400);
/// How long what it writes in the place of its field stands still before that
/// is taken for a question: one that only draws itself has not asked yet.
const ASKS_AFTER: Duration = Duration::from_secs(1);

/// What an agent woken for words shows in the place of its field.
struct Asked {
    text: String,
    /// It is a question: the agent's Status says so, or a list to choose from
    /// is there. A line of its shell, or of what it loads, is none.
    sure: bool,
    /// From when on what is typed is for that.
    from: Instant,
    /// How much waited for its field by then: what was typed since is the
    /// answer.
    held: usize,
    /// It stands in the lower half of its Terminal.
    low: bool,
}
/// From when on it is worth telling that something is being opened.
pub(in super::super) const SHOW_AFTER: Duration = Duration::from_millis(300);
/// How high the notice of it is with one line, in points.
const HIGH: f64 = 34.;
/// What its buttons add to it where they stand under its words.
const UNDER: f64 = 32.;

/// What can be pressed beside what went wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Beside {
    /// To a computer that did not answer, once more.
    Again,
    /// On without a list of projects that does not read: with its last copy,
    /// or with a new one.
    Copy,
    New,
}

impl Beside {
    fn words(self) -> &'static str {
        match self {
            Beside::Again => crate::app::computers::TRY_AGAIN,
            Beside::Copy => crate::app::projects::Recover::words(false),
            Beside::New => crate::app::projects::Recover::words(true),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Beside::Again => "again",
            Beside::Copy => "copy",
            Beside::New => "new",
        }
    }
}
// A cold login script can leave the kernel echoing input for most of
// a second. A shell with an intentionally empty prompt must still work.
const SILENT_SHELL_WAIT: Duration = Duration::from_millis(1200);

// A split or helper can change the host's focus before its reply reaches
// this window. When another launch supersedes it, keep only the receipt.
// The earlier launch's input must never travel with the later one.
enum EarlierFocus {
    Waiting(mpsc::Receiver<Result<u32, String>>),
    Selected(u32),
}

#[derive(Clone, Copy)]
pub(in super::super) enum Shortcut {
    Tab,
    Split(u32),
}

enum Launch {
    Restoring(Shortcut),
    Sent {
        result: mpsc::Receiver<Result<u32, String>>,
        selects: bool,
    },
    Opened(u32),
}

pub(in super::super) struct Opening {
    route: Connection,
    interruptions: u64,
    label: String,
    /// The workspace that is being made and will have this Terminal.
    start: Option<u64>,
    from: Option<u32>,
    launch: Launch,
    earlier: Vec<EarlierFocus>,
    since: Instant,
    deadline: Instant,
    blank_until: Option<Instant>,
    #[cfg(target_os = "linux")]
    previous_paste: Option<usize>,
    held: Vec<Input>,
    bytes: usize,
    /// Words from a review or a file are among them: an Agent takes those,
    /// not the shell that starts it. What they hold leaves once they are in.
    words: Vec<Words>,
    /// They are for an agent that runs already: one that tells no status
    /// of its own, as a Codex typed in its shell, takes them once its
    /// program is known in front with bracketed paste (0.29).
    running: bool,
    /// The Terminal of the agent they are for, which slept and was asked to
    /// wake for them: until it did, that shows its last screen and takes
    /// nothing.
    wakes: Option<u32>,
    /// Since when the agent woken for them shows its field. What it asks
    /// first, as how to go on with a long conversation, reads a paste as
    /// well, and would take them for its answer.
    field_since: Option<Instant>,
    /// What it asks in the place of its field: the person answers that there
    /// while the words wait on. And the rows it showed as it slept, which
    /// ask nothing.
    question: Option<Asked>,
    slept: Vec<String>,
    /// It updates agents: what its name says after "Update ", for the
    /// window to follow it by its number to its end.
    update: Option<String>,
    /// It starts a chat: what is typed for it waits until its program said
    /// it is one, for the chat's field.
    chat: bool,
    /// The workspace it opens in, where the window names it, and what keeps
    /// a new Terminal in front taken for it there until its number comes.
    into: Option<(String, Arc<()>)>,
    /// The ended run of an action that this one takes the place of, or the
    /// chat in which nothing was said: its tab goes once this one is there.
    instead_of: Option<u32>,
    /// A run was closed for it: where the focus went with that is nobody's
    /// choice.
    closed: bool,
    /// Its Terminal was in the list. Where that is there no more, it was
    /// closed before it took anything.
    listed: bool,
    /// Where Search found what was said in the conversation it opens: its
    /// find bar opens there once it is in front, unless something was typed
    /// for it by then.
    place: Option<Place>,
}

impl Opening {
    fn new(route: Connection, label: String, from: Option<u32>, launch: Launch) -> Self {
        Self {
            interruptions: route.interruptions(),
            route,
            label,
            start: None,
            from,
            launch,
            earlier: Vec::new(),
            since: Instant::now(),
            deadline: Instant::now() + OPEN_WAIT,
            blank_until: None,
            #[cfg(target_os = "linux")]
            previous_paste: None,
            held: Vec::new(),
            bytes: 0,
            words: Vec::new(),
            running: false,
            wakes: None,
            field_since: None,
            question: None,
            slept: Vec::new(),
            update: None,
            chat: false,
            into: None,
            instead_of: None,
            closed: false,
            listed: false,
            place: None,
        }
    }

    /// Whether it is of what goes to another window: by its Terminal, where
    /// the list has that, else by the workspace it opens in or is made with,
    /// else by what was in front as it began.
    fn goes(&mut self, goes: &Goes, started: impl Fn(u64) -> bool, listed: &[u32]) -> bool {
        let known = match &mut self.launch {
            Launch::Restoring(_) => None,
            Launch::Opened(id) => Some(*id),
            Launch::Sent { result, .. } => result.try_recv().ok().and_then(|told| {
                // Told, and taken in by whichever window has it then.
                let id = told.as_ref().ok().copied();
                let (tell, again) = mpsc::channel();
                let _ = tell.send(told);
                *result = again;
                id
            }),
        };
        if let Some(id) = known.filter(|id| listed.contains(id)) {
            return goes.has(id);
        }
        match (&self.into, self.start) {
            (Some((workspace, _)), _) => goes.workspace(workspace),
            (None, Some(start)) => started(start),
            (None, None) => self.from.is_some_and(|from| goes.has(from)),
        }
    }

    fn limit_input(&mut self, view: View) {
        let wait = if self.start.is_some() && !matches!(self.launch, Launch::Opened(_)) { START_INPUT_WAIT } else { INPUT_WAIT };
        self.deadline = self.deadline.min(Instant::now() + wait);
        view.waker().wake_after(wait + Duration::from_millis(1));
    }

    /// The time an agent has to wake begins anew, once half of it is over.
    fn more_time(&mut self, view: View) {
        if self.deadline.saturating_duration_since(Instant::now()) < wake_wait() / 2 {
            self.wake_until(view);
        }
    }

    fn wake_until(&mut self, view: View) {
        self.deadline = Instant::now() + wake_wait();
        view.waker().wake_after(wake_wait() + Duration::from_millis(1));
    }

    /// Whether words were sent to an agent that slept, which only the person
    /// takes back.
    fn for_sleeper(&self) -> bool {
        self.wakes.is_some() && !self.words.is_empty()
    }

    /// Whether nothing goes with it where the person turns to something else.
    fn loses_nothing(&self) -> bool {
        self.held.is_empty() || self.for_sleeper() && !self.typed()
    }

    /// What was typed for it goes nowhere, and what was sent waits on.
    fn untype(&mut self) {
        self.held = self.words.iter().map(|words| Input::Paste(words.text.clone())).collect();
        self.bytes = self.words.iter().map(|words| words.text.len()).sum();
        if let Some(asked) = &mut self.question {
            asked.held = self.held.len();
        }
    }

    /// `why` what was sent does not go in, and where it is now: notes still
    /// wait where they were written, and other words go on the clipboard.
    fn not_sent(&self, view: View, why: &str) -> String {
        let loose: Vec<&str> = self.words.iter().filter(|words| words.notes.is_none() && words.files.is_empty()).map(|words| words.text.as_str()).collect();
        if loose.is_empty() || view.set_pasteboard_text(&loose.join("\n\n")).is_err() {
            return why.to_owned();
        }
        format!("{}. What you sent is on the clipboard.", why.trim_end_matches('.'))
    }

    /// Whether something was typed for it, beside the words it is given.
    fn typed(&self) -> bool {
        self.held.len() > self.words.len()
    }

    /// Whether what stands in the place of the field of the agent woken for
    /// its words is there to stay, and what is typed goes to that.
    fn reads(&self) -> bool {
        self.question.as_ref().is_some_and(|asked| asked.from <= Instant::now())
    }

    /// Whether that asks the person something before it takes them.
    fn asks(&self) -> bool {
        self.reads() && self.question.as_ref().is_some_and(|asked| asked.sure)
    }

    /// What was typed since that stands there, which is the answer.
    fn answer(&mut self) -> Vec<Input> {
        match &self.question {
            Some(asked) if self.reads() => self.held.split_off(asked.held.min(self.held.len())),
            _ => Vec::new(),
        }
    }

    // A login shell can attach before its editor disables kernel echo.
    // Release type-ahead when it draws a prompt, enables bracketed paste,
    // or enters its alternate screen. Bound the wait for a silent shell.
    // Only the actual terminal mode can authorize a multiline paste.
    fn awaiting_prompt(&mut self, view: View, pane: &pane::Pane, bar: Option<&Bar>) -> bool {
        if !self.words.is_empty() {
            let facts = bar.and_then(|bar| bar.terminal_facts(pane.id));
            let known = facts.and_then(|facts| crate::agents::Agent::offered(facts.agent()));
            let agent = facts.is_some_and(|facts| !facts.status.is_empty() || self.running && known.is_some());
            let live = lock(&pane.live);
            let reads = agent && live.screen.modes().bracketed_paste;
            if self.wakes.is_none() {
                return !reads;
            }
            let says = facts.is_some_and(|facts| facts.attention_status() == "blocked");
            let now = Instant::now();
            // It draws its field anew while it opens the conversation: the
            // field has to stay a moment.
            if reads && !says && known.is_none_or(|known| crate::chat::field_stands(&live.screen, known)) {
                self.question = None;
                let since = *self.field_since.get_or_insert_with(|| {
                    view.waker().wake_after(FIELD_STAYS + Duration::from_millis(1));
                    now
                });
                return since.elapsed() < FIELD_STAYS;
            }
            self.field_since = None;
            let rows = live.screen.rows();
            let new = rows.iter().any(|row| !row.trim().is_empty() && !self.slept.contains(row));
            let text = rows.join("\n");
            let same = self.question.as_ref().is_some_and(|asked| asked.text == text);
            if !new && !says {
                self.question = None;
            } else if !self.reads() && (says || !same) {
                // One that says itself that it asks does so already. What
                // the answer changes there leaves it the question it is.
                let from = if says { now } else { now + ASKS_AFTER };
                let low = live.screen.cursor().row * 2 >= rows.len();
                let held = self.question.take().filter(|_| same).map_or(self.held.len(), |asked| asked.held);
                self.question = Some(Asked { text, sure: false, from, held, low });
                view.waker().wake_after(ASKS_AFTER + Duration::from_millis(1));
            }
            if let Some(asked) = &mut self.question {
                let list = crate::chat::list_stands(&live.screen, known).is_some_and(|at| !self.slept.contains(&rows[at]));
                // That it asks whether its folder is trusted its Status says
                // only until the answer is begun.
                asked.sure = says || list || crate::core::asks_for_trust(&live.screen);
            }
            return true;
        }
        // Keep an empty queue until the prompt too. A keystroke can land
        // just after the initial blank screen has attached.
        if !bar
            .and_then(|b| b.terminal_facts(pane.id))
            .is_some_and(|f| crate::core::SHELLS.contains(&f.program.as_str()))
        {
            return false;
        }
        let live = lock(&pane.live);
        let cursor = live.screen.cursor();
        let modes = live.screen.modes();
        drop(live);
        if cursor.row != 0 || cursor.col != 0 || modes.bracketed_paste || modes.alt_screen {
            return false;
        }
        let now = Instant::now();
        now < *self.blank_until.get_or_insert_with(|| {
            // A slow connection may already have used most of the input
            // deadline. Leave time to send the line to a confirmed pane.
            let remaining = self.deadline.saturating_duration_since(now);
            let limit = SILENT_SHELL_WAIT.min(remaining.saturating_sub(Duration::from_millis(100)));
            view.waker().wake_after(limit + Duration::from_millis(1));
            now + limit
        })
    }

    fn superseded(mut self) -> Vec<EarlierFocus> {
        // Bound a continuous run of shortcuts on a stalled connection.
        // Unknown changes to focus still stop input delivery.
        if self.earlier.len() == 32 {
            self.earlier.remove(0);
        }
        match self.launch {
            Launch::Opened(id) => self.earlier.push(EarlierFocus::Selected(id)),
            Launch::Sent {
                result,
                selects: true,
            } => self.earlier.push(EarlierFocus::Waiting(result)),
            _ => {}
        }
        self.earlier
    }

    fn awaiting_focus(&mut self) -> bool {
        let mut waiting = false;
        self.earlier.retain_mut(|prior| {
            if let EarlierFocus::Waiting(rx) = prior {
                match rx.try_recv() {
                    Ok(Ok(id)) => *prior = EarlierFocus::Selected(id),
                    Err(mpsc::TryRecvError::Empty) => waiting = true,
                    Err(mpsc::TryRecvError::Disconnected) | Ok(Err(_)) => return false,
                }
            }
            true
        });
        waiting
    }

    fn expected(&self, focus: Option<u32>) -> bool {
        self.closed
            || focus == self.from
            || self
                .earlier
                .iter()
                .any(|f| matches!(f, EarlierFocus::Selected(id) if Some(*id) == focus))
    }
}

impl Viewer {
    /// Takes out the launch on its way, where it goes to another window, with
    /// what was typed for it; and what waits there for agents that slept.
    pub(in super::super) fn opening_part(&mut self, route: &Connection, goes: &Goes, started: impl Fn(u64) -> bool) -> (Option<Opening>, Vec<Opening>) {
        let listed = self.bar_at(route).map(Bar::ids).unwrap_or_default();
        let actions = &mut self.project_actions;
        let opening = actions.opening.take_if(|job| job.route.same(route) && job.goes(goes, started, &listed));
        let waiting = actions.waiting.extract_if(.., |job| job.route.same(route) && job.wakes.is_some_and(|id| goes.has(id)));
        (opening, waiting.collect())
    }

    /// Goes on with what waits for agents that slept, whatever is in front.
    pub(in super::super) fn join_waiting(&mut self, view: View, waiting: Vec<Opening>) {
        if !waiting.is_empty() {
            self.project_actions.waiting.extend(waiting);
            view.waker().wake();
        }
    }

    /// Lets go of one from another window, which is not in front here: its
    /// Terminal opens all the same, and nothing typed for it goes elsewhere.
    /// What was sent to an agent that slept waits on.
    pub(in super::super) fn leave_opening(&mut self, view: View, job: Opening) {
        if !self.aside(view, job).held.is_empty() {
            self.tell_failure(view, "Window left · input discarded");
        }
    }

    /// Goes on with one from another window, where what it was opened from is
    /// in front here now. `turned` are the row keys pages have now for those
    /// they had.
    pub(in super::super) fn join_opening(&mut self, view: View, mut job: Opening, turned: &[(u32, u32)]) {
        job.from = job.from.map(|key| turned.iter().find(|(was, _)| *was == key).map_or(key, |(_, now)| *now));
        if let (Some((workspace, waiting)), Some(bar)) = (&mut job.into, &mut self.bar) {
            *waiting = bar.projects.asking(workspace.clone(), bar.ids());
        }
        #[cfg(target_os = "linux")]
        {
            job.previous_paste = view.pending_paste();
        }
        self.put_aside(view);
        self.project_actions.opening = Some(job);
        view.request_frame();
    }

    pub(in super::super) fn opening(&self) -> bool {
        // On a fresh profile the project list can arrive after the user
        // entered Settings or opened a picker. Let the first shell finish
        // behind that screen without taking its text, shortcuts or IME.
        if self.blocking_dialog() || self.starting.writing() {
            return false;
        }
        self.front_on_its_way() || self.project_actions.failure.is_some()
    }

    /// Whether something else is to come in front in a moment: a Terminal,
    /// another computer, the page of a folder.
    pub(in super::super) fn front_on_its_way(&self) -> bool {
        self.project_actions.opening.is_some() || self.fleet.connecting_to().is_some() || self.given.coming()
    }

    // A shortcut can arrive before the first restored layout. Resolving
    // it against the empty window would open a shell in the home folder.
    pub(in super::super) fn open_from_selection(&mut self, view: View, shortcut: Shortcut) {
        if self.wait_for_selection(shortcut) {
            self.track_opening(view, "restored workspace".into(), Launch::Restoring(shortcut));
            return;
        }
        match shortcut {
            Shortcut::Tab => self.new_tab(view),
            Shortcut::Split(side) => self.new_pane(view, side),
        }
    }

    fn wait_for_selection(&self, shortcut: Shortcut) -> bool {
        self.bar.as_ref().is_some_and(|bar| {
            !self.told
                || (matches!(shortcut, Shortcut::Tab)
                    && !bar.projects.ready
                    && bar.projects.busy())
        })
    }

    /// Whether the line of what is being opened stands at the foot, or that of
    /// what waits for the agent of the Terminal in front.
    pub(in super::super) fn opening_told(&self) -> bool {
        self.opening() || self.waits_here().is_some()
    }

    /// Which of what was sent to agents that slept waits for the one whose
    /// Terminal is in front.
    fn waits_here(&self) -> Option<usize> {
        let covered = self.blocking_dialog() || self.starting.writing() || self.page_in_front() || self.files.is_some() || self.changes.is_some();
        if covered || self.connection.stale() {
            return None;
        }
        self.waits_for_agent(self.panes.get(self.focused)?.id)
    }

    /// Which of them waits for the agent of Terminal `id`, on the computer in
    /// front.
    fn waits_for_agent(&self, id: u32) -> Option<usize> {
        self.project_actions.waiting.iter().position(|job| job.wakes == Some(id) && self.connection.same(&job.route))
    }

    /// The person turned to something else. What was sent to an agent that
    /// slept waits on by itself, and only its receipt is left here.
    fn aside(&mut self, view: View, mut job: Opening) -> Opening {
        let Some(id) = job.wakes.filter(|_| job.for_sleeper()) else { return job };
        let mut receipt = Opening::new(job.route.clone(), String::new(), job.from, Launch::Opened(id));
        (receipt.earlier, receipt.interruptions) = (std::mem::take(&mut job.earlier), job.interruptions);
        job.untype();
        job.launch = Launch::Opened(id);
        self.project_actions.waiting.push(job);
        view.waker().wake();
        receipt
    }

    fn put_aside(&mut self, view: View) -> Option<Opening> {
        let job = self.project_actions.opening.take()?;
        Some(self.aside(view, job))
    }

    /// The person takes back what they sent to an agent that slept: Escape in
    /// its Terminal, a press on the line of it, or its tab closed.
    fn taken_back(&mut self, view: View, job: &Opening) {
        let waits = job.words.iter().any(|words| words.notes.is_some() || !words.files.is_empty());
        let says = job.not_sent(view, if waits { "Not sent. The notes still wait." } else { "Not sent." });
        self.toast(view, None, says, None);
        view.request_frame();
    }

    /// Takes back what waits for the agent of the Terminal in front; whether
    /// anything did.
    pub(in super::super) fn take_back_here(&mut self, view: View) -> bool {
        let Some(at) = self.waits_here() else { return false };
        let job = self.project_actions.waiting.remove(at);
        self.taken_back(view, &job);
        true
    }

    fn track_opening(&mut self, view: View, label: String, launch: Launch) {
        let interruptions = self.connection.interruptions();
        let earlier = self
            .put_aside(view)
            .or_else(|| self.project_actions.pressed_launch.take())
            .filter(|job| {
                self.connection.same(&job.route) && job.interruptions == interruptions && Instant::now() < job.deadline
            })
            .map(Opening::superseded)
            .unwrap_or_default();
        let from = self.bar.as_ref().and_then(Bar::focus);
        self.project_actions.opening = Some(Opening {
            earlier,
            #[cfg(target_os = "linux")]
            previous_paste: view.pending_paste(),
            ..Opening::new(self.connection.clone(), label, from, launch)
        });
        view.waker().wake_after(OPEN_WAIT + Duration::from_millis(1));
        view.waker().wake_after(SHOW_AFTER + Duration::from_millis(1));
        view.request_frame();
    }

    #[cfg(target_os = "linux")]
    pub(in super::super) fn check_pending_paste(&mut self, view: View, moved: bool) {
        let Some(job) = &self.project_actions.opening else {
            if moved {
                view.cancel_paste();
            }
            return;
        };
        let Some(ticket) = view.pending_paste() else { return };
        // Only the launch receipt can authorize crossing a pane change.
        let selected = matches!(job.launch, Launch::Opened(id)
            if self.panes.get(self.focused).is_some_and(|pane| pane.id == id));
        if job.previous_paste == Some(ticket) || !self.opening() || (moved && !selected) {
            view.cancel_paste();
        } else if view.claim_opening_paste() && let Some(job) = &mut self.project_actions.opening {
            job.limit_input(view);
        }
    }

    pub(in super::super) fn begin_opening(&mut self, view: View, label: String, selects: bool) -> mpsc::Sender<Result<u32, String>> {
        let (tx, result) = mpsc::channel();
        self.track_opening(view, label, Launch::Sent { result, selects });
        tx
    }

    /// The same for a press that opens one. Where its computer is not there
    /// the window says why, and nothing is asked of it: what was said not to
    /// be done does not come later after all.
    pub(in super::super) fn press_opens(&mut self, view: View, label: String, selects: bool) -> Option<mpsc::Sender<Result<u32, String>>> {
        (!self.pressed_unreached(view)).then(|| self.begin_opening(view, label, selects))
    }

    /// The same for a Terminal that updates agents, which the window
    /// follows by its number once its computer opened it.
    pub(in super::super) fn press_opens_update(&mut self, view: View, label: String, updates: String) -> Option<mpsc::Sender<Result<u32, String>>> {
        let tx = self.press_opens(view, label, false)?;
        if let Some(job) = &mut self.project_actions.opening {
            job.update = Some(updates);
        }
        Some(tx)
    }

    pub(in super::super) fn start_terminal(&mut self, view: View, request: Request, name: Option<&'static str>) {
        let label = name.unwrap_or(match &request {
            Request::Helper { .. } => "helper",
            Request::Beside { .. } => "split",
            _ => "terminal",
        });
        let selects = matches!(request, Request::Beside { .. } | Request::Helper { focus: true, .. });
        let Some(answer) = self.press_opens(view, label.into(), selects) else { return };
        self.opening_for(&request);
        if self
            .requests
            .send((request, Some(Asker::Opened(answer))))
            .is_err()
        {
            self.opening_failed(view, "Could not open terminal.");
        }
    }

    /// A Terminal that is open already comes to the front, and what is typed
    /// before it shows is for it.
    pub(in super::super) fn go_to_opened(&mut self, view: View, label: String, id: u32) {
        let answer = self.begin_opening(view, label, false);
        if answer.send(Ok(id)).is_ok() {
            view.waker().wake();
        }
    }

    /// What is typed from now on is for the workspace that is being made,
    /// not for the Terminal still in front, until the user turns to
    /// something else. The sender tells its Terminal once it is there.
    pub(in super::super) fn wait_for_start(&mut self, view: View, start: u64, label: String) -> mpsc::Sender<Result<u32, String>> {
        let answer = self.begin_opening(view, label, false);
        if let Some(job) = &mut self.project_actions.opening {
            job.start = Some(start);
            job.deadline = Instant::now() + START_WAIT;
            view.waker().wake_after(START_WAIT + Duration::from_millis(1));
        }
        answer
    }

    /// The words on their way are for an agent that runs already.
    pub(in super::super) fn opening_for_running_agent(&mut self) {
        if let Some(job) = &mut self.project_actions.opening {
            job.running = true;
        }
    }

    /// Whether words are to wait for the agent of Terminal `id` to have its
    /// field: it sleeps, or others wait for that already.
    pub(in super::super) fn is_to_wake(&self, id: u32) -> bool {
        self.bar.as_ref().is_some_and(|bar| bar.sleeps(id)) || self.waits_for_agent(id).is_some()
    }

    /// The words on their way are for the agent of Terminal `id`, which
    /// sleeps, and wakes now. What waits for it already goes with them.
    pub(in super::super) fn opening_wakes(&mut self, view: View, id: u32) {
        let before = self.waits_for_agent(id).map(|at| self.project_actions.waiting.remove(at));
        let Some(job) = &mut self.project_actions.opening else { return };
        job.wakes = Some(id);
        if let Some(before) = before {
            (job.held, job.words, job.bytes, job.slept) = (before.held, before.words, before.bytes, before.slept);
        }
        job.wake_until(view);
    }

    /// Of the agents asked to wake, those of `parts` were not: words for them
    /// go nowhere, and why is said in their place. Whether any waited.
    pub(in super::super) fn not_woken(&mut self, view: View, parts: &[(Connection, Vec<u32>)], why: &str) -> bool {
        let theirs = |job: &mut Opening| job.wakes.is_some_and(|id| parts.iter().any(|(route, ids)| route.same(&job.route) && ids.contains(&id)));
        let (first, others) = (self.project_actions.opening.take_if(theirs), self.project_actions.waiting.extract_if(.., theirs).collect::<Vec<_>>());
        let waited = first.is_some() || !others.is_empty();
        if let Some(job) = first {
            let says = job.not_sent(view, why);
            self.opening_failed(view, &says);
        }
        for job in others {
            let says = job.not_sent(view, why);
            self.toast_failed(view, says);
        }
        waited
    }

    /// Whether words still wait for the agent of Terminal `id` to wake; and
    /// why they cannot be given to it, where it did not.
    fn wakes_for(&self, id: u32) -> Result<bool, String> {
        let Some(bar) = &self.bar else { return Ok(false) };
        match bar.sleep(id) {
            Some((asleep::NOT_WOKEN, why)) => Err(why.to_owned()),
            Some((asleep::ASLEEP | asleep::WAKING, _)) => Ok(true),
            // Its Pane is told a moment after the list, and takes nothing
            // before.
            _ => Ok(self.panes.iter().any(|pane| pane.id == id && pane.asleep)),
        }
    }

    /// The launch on its way takes the place of an action's earlier run:
    /// one that ended gives its tab up once this one is there, one that ran
    /// was `closed` for it.
    pub(in super::super) fn opening_instead_of(&mut self, run: u32, closed: bool) {
        if let Some(job) = &mut self.project_actions.opening {
            (job.instead_of, job.closed) = ((!closed).then_some(run), closed);
        }
    }

    /// The launch on its way is of a conversation Search found by what was
    /// said in it.
    pub(in super::super) fn opening_at(&mut self, place: Place) {
        if let Some(job) = &mut self.project_actions.opening {
            job.place = Some(place).filter(|place| !place.words.is_empty());
        }
    }

    /// Whether the launch on its way starts a chat.
    pub(in super::super) fn opening_chat(&mut self, chat: bool) {
        if let Some(job) = &mut self.project_actions.opening {
            job.chat = chat;
        }
    }

    /// What the launch on its way opens: whether it is a chat, and the
    /// workspace it opens in where the request names it, or a Split opens
    /// beside a Terminal of one.
    pub(in super::super) fn opening_for(&mut self, request: &Request) {
        self.opening_chat(starts_chat(request));
        self.opening_in(self.opens_in(request));
    }

    fn opens_in(&self, request: &Request) -> Option<String> {
        match request {
            Request::WorkspaceProgram { workspace, .. } => Some(workspace.clone()),
            Request::Beside { id, .. } => self.bar.as_ref().and_then(|bar| bar.workspace_id(*id)).map(str::to_owned),
            _ => None,
        }
    }

    /// The workspace the launch on its way opens in: its Terminal is that
    /// one's from when its number comes, and a new Terminal in front is
    /// taken for it until then.
    fn opening_in(&mut self, workspace: Option<String>) {
        let (Some(workspace), Some(bar), Some(job)) = (workspace, &mut self.bar, &mut self.project_actions.opening) else { return };
        let waiting = bar.projects.asking(workspace.clone(), bar.ids());
        job.into = Some((workspace, waiting));
    }

    /// Whether the window waits for a start to go there.
    pub(in super::super) fn waits_for(&self, start: u64) -> bool {
        self.project_actions.opening.as_ref().is_some_and(|job| job.start == Some(start))
    }

    pub(in super::super) fn stop_waiting(&mut self, view: View) {
        self.put_aside(view);
        view.request_frame();
    }

    pub(in super::super) fn open_workspace_tab(&mut self, view: View, id: String) {
        let ws = self.bar.as_ref().and_then(|bar| bar.projects.find(&id)).cloned();
        // Its computer has not told its workspaces yet: the row is of a
        // folder, and its id is this window's own.
        if let Some(ws) = ws.as_ref().filter(|ws| projects::Projects::stands_in(&ws.id)) {
            let (argv, start, env) = self.connection.shell(&self.settings);
            let cwd = if ws.folder.is_empty() { start } else { ws.folder.clone() };
            return self.start_terminal(view, Request::Open { argv, cwd, env }, None);
        }
        let id = ws.as_ref().map_or(id, |ws| ws.id.clone());
        let route = self.connection.clone();
        let label = ws
            .map(|ws| {
                if ws.name.is_empty() || ws.name == ws.project {
                    ws.project.clone()
                } else {
                    format!("{} · {}", ws.project, ws.name)
                }
            })
            .unwrap_or_else(|| "terminal".into());
        let Some(tx) = self.press_opens(view, label, false) else { return };
        self.opening_in(Some(id.clone()));
        let waker = view.waker();
        if std::thread::Builder::new()
            .name("open-project".into())
            .spawn(move || {
                let r = projects::request(&route, &["open", &id]).and_then(|body| {
                    projects::read(&body)
                        .and_then(|v| projects::number(&body, v.get("terminal")?))
                        .ok_or_else(|| "Check this computer before opening another tab.".to_owned())
                });
                if tx.send(r).is_ok() {
                    waker.wake();
                }
            })
            .is_err()
        {
            self.opening_failed(view, "Could not open workspace.");
        }
    }

    // Even the *next* Return may submit a draft that belongs to the old shell.
    // Leave the guard in place until the user acknowledges or navigates.
    pub(in super::super) fn opening_failed(&mut self, view: View, message: &str) {
        #[cfg(target_os = "linux")]
        view.cancel_paste();
        self.put_aside(view);
        self.fall_refused();
        (self.project_actions.again, self.project_actions.recover) = (None, Default::default());
        self.project_actions.failure = Some(message.chars().filter(|c| !c.is_control()).take(512).collect());
        view.request_frame();
    }

    /// Another tab came in front before it was there: that is said only
    /// where something was typed for it, which goes nowhere.
    fn opening_left(&mut self, view: View, job: Opening) {
        let nothing = job.loses_nothing();
        self.aside(view, job);
        if nothing {
            view.request_frame();
        } else {
            self.opening_failed(view, "Focus changed · input discarded");
        }
    }

    /// Says why something asked could not be done, where a failed opening
    /// says it, leaving an opening under way as it is; behind Settings or
    /// another card that place is hidden, and a notice over all says it.
    pub(in super::super) fn tell_failure(&mut self, view: View, message: &str) {
        if self.blocking_dialog() || self.starting.writing() {
            return self.toast_failed(view, message);
        }
        (self.project_actions.again, self.project_actions.recover) = (None, Default::default());
        self.project_actions.failure = Some(message.chars().filter(|c| !c.is_control()).take(512).collect());
        view.request_frame();
    }

    /// Whether what is in front stands over the foot of the Terminals: a
    /// page of the middle, a pull request's, the actions of a project. What
    /// went wrong is said over it.
    pub(in super::super) fn page_in_front(&self) -> bool {
        self.middle_open() || self.pull_page.is_some() || self.desk.page.is_some()
    }

    /// The buttons that stand beside what went wrong, the last first: the one
    /// that waits for a computer once more, where it is said that this one did
    /// not answer, or the ways to go on without a list that does not read.
    fn beside_failure(&self) -> impl Iterator<Item = (Beside, i32)> + use<> {
        let (failed, actions) = (self.project_actions.failure.is_some(), &self.project_actions);
        let all = [(Beside::New, actions.recover.new), (Beside::Copy, actions.recover.copy), (Beside::Again, actions.again.is_some())];
        let scale = self.glyphs.scale;
        all.into_iter().filter(move |(_, there)| failed && *there).map(move |(what, _)| (what, crate::app::look::button_wide(what.words(), false, scale)))
    }

    /// The same, where each is.
    fn beside_buttons(&self) -> Vec<(Beside, Rect)> {
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        let (area, _, under) = self.opening_area(&self.opening_says().0);
        let mut end = area.x + area.width - px(if under { 8. } else { 12. + 30. + 6. });
        let y = area.y + if under { area.height - px(26. + 8.) } else { (area.height - px(26.)) / 2 };
        let placed = self.beside_failure().map(|(what, width)| {
            let at = Rect { x: end - width, y, width, height: px(26.) };
            end = at.x - px(6.);
            (what, at)
        });
        placed.collect()
    }

    /// A press on one: it goes there again as the press before did, or on
    /// without the list.
    fn beside_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Mouse(m) = event else { return false };
        if m.kind != MouseKind::Down || m.button != 0 {
            return false;
        }
        let Some((what, _)) = self.beside_buttons().into_iter().find(|(_, r)| r.contains(m.x, m.y)) else { return false };
        match what {
            Beside::Again => {
                self.project_actions.failure = None;
                if let Some((computer, then)) = self.project_actions.again.take() {
                    self.go_again(view, computer, then);
                }
            }
            Beside::Copy | Beside::New => self.recover_projects(view, self.connection.name().to_owned(), what == Beside::New),
        }
        view.request_frame();
        true
    }

    /// What went wrong, said over a page: Esc, a press or a command puts the
    /// words away, and what is typed stays the page's.
    pub(in super::super) fn failure_input(&mut self, view: View, event: &Event) -> bool {
        if self.project_actions.failure.is_none() || !self.page_in_front() || !self.opening() {
            return false;
        }
        if self.beside_input(view, event) {
            return true;
        }
        let on_it = matches!(event, Event::Mouse(m) if self.opening_area(&self.opening_says().0).0.contains(m.x, m.y));
        let press = matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down);
        let (escape, command) = (is_escape(event), leaves_opening(event));
        if escape || press || command {
            self.project_actions.failure = None;
            view.request_frame();
        }
        on_it || escape
    }

    pub(in super::super) fn opening_input(&mut self, view: View, event: &Event) -> bool {
        let press = matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down);
        if press || matches!(event, Event::Focus(false) | Event::Close | Event::Command(_)) {
            self.project_actions.pressed_launch = None;
        }
        if !self.opening() {
            // What was sent waits on whatever is pressed, but its own line.
            let line = press && self.waits_here().is_some() && matches!(event, Event::Mouse(m) if self.opening_area(&self.opening_says().0).0.contains(m.x, m.y));
            return line && self.take_back_here(view);
        }
        if self.project_actions.opening.is_some()
            && matches!(event, Event::Command(n) if matches!(Command::numbered(*n),
                Some(Command::NewTerminal | Command::NewPaneRight | Command::NewPaneBelow)))
        {
            // Let begin_opening replace the pending launch, preserving
            // any focus changes that are already in flight.
            return false;
        }
        if self.beside_input(view, event) {
            return true;
        }
        if self.steps_input(view, event) {
            return true;
        }
        // What the agent asks that was woken for words is answered in its
        // Terminal as ever, while they wait on.
        let answers = self.answers_question(event);
        let press = press && !answers;
        let (escape, command) = (is_escape(event), leaves_opening(event));
        if escape || command || press || matches!(event, Event::Close) {
            let clicked_notice = matches!(event, Event::Mouse(m) if self.opening_area(&self.opening_says().0).0.contains(m.x, m.y));
            self.fleet.cancel_visit();
            self.given.let_go();
            // Why something went wrong is put away first.
            let back = (escape || clicked_notice) && self.project_actions.failure.is_none();
            if back && let Some(job) = self.project_actions.opening.take_if(|job| job.for_sleeper()) {
                self.taken_back(view, &job);
            }
            if let Some(mut job) = self.put_aside(view)
                && press
                && !clicked_notice
            {
                // A row can open its workspace on mouse-up. Cancel the input
                // on press, but keep its receipt until this click finishes.
                job.held.clear();
                self.project_actions.pressed_launch = Some(job);
            }
            self.project_actions.failure = None;
            view.request_frame();
            return escape || clicked_notice;
        }
        if let Event::Key(key) = event
            && key.kind == Some(KeyKind::Down)
            && self.shortcut(view, key)
        {
            return true;
        }
        // Said over a pull request's page, which keeps the keys.
        if self.project_actions.failure.is_some() && self.pull_has_keys() {
            return false;
        }
        if self.fleet.connecting_to().is_some() || self.project_actions.failure.is_some() {
            // There is no trusted input destination while dialing. Keep the
            // requested visit, but never send these keys, even on success.
            if self.project_actions.failure.is_none()
                && (matches!(event, Event::Text(_) | Event::Paste(_) | Event::Drop { .. })
                    || matches!(event, Event::Key(k) if k.kind == Some(KeyKind::Down)))
            {
                self.opening_failed(view, "Typed before connecting · nothing sent");
            }
            return matches!(
                event,
                Event::Text(_) | Event::Paste(_) | Event::Key(_) | Event::Drop { .. }
            );
        }
        if self.given.coming() {
            view.request_frame();
            return self.given.hold(event);
        }
        if answers {
            return false;
        }
        let Some(job) = &mut self.project_actions.opening else {
            return false;
        };
        if matches!(event, Event::Focus(false) | Event::Visible(false)) && job.typed() {
            self.opening_failed(view, "Window left · input discarded");
            return false;
        }
        let input = match event {
            Event::Text(text) => Input::Keys(text.as_bytes().to_vec()),
            Event::Paste(text) => Input::Paste(text.clone()),
            Event::Key(key) => {
                // Releasing the shortcut that created the tab, or sent what
                // waits, isn't typing, nor is the first key of the one that
                // brings another app in front.
                if !job.typed() && key.kind != Some(KeyKind::Down) {
                    return true;
                }
                Input::Physical(key.clone())
            }
            Event::Drop { .. } => {
                self.opening_failed(view, "Wait for the terminal before dropping files.");
                return true;
            }
            _ => return false,
        };
        if job.held.is_empty() {
            job.limit_input(view);
            view.request_frame();
        }
        job.bytes = job.bytes.saturating_add(input.size());
        if job.held.len() >= 1024 || job.bytes > 8 << 20 {
            self.opening_failed(view, "Input too large · nothing sent");
        } else {
            job.held.push(input);
        }
        true
    }

    /// Whether `event` goes to what the agent asks that was woken for the
    /// words on their way: what is typed there, and a press on its text.
    fn answers_question(&self, event: &Event) -> bool {
        let Some(job) = self.project_actions.opening.as_ref().filter(|job| job.reads()) else { return false };
        let Some(pane) = self.panes.get(self.focused).filter(|pane| matches!(job.launch, Launch::Opened(id) if pane.id == id)) else { return false };
        match event {
            Event::Mouse(m) => {
                let text = Rect { x: pane.at.0 as i32, y: pane.at.1 as i32, width: pane.room.0 as i32, height: pane.room.1 as i32 };
                text.contains(m.x, m.y) && !self.opening_area(&self.opening_says().0).0.contains(m.x, m.y)
            }
            event => matches!(event, Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Drop { .. }),
        }
    }

    /// Words for the Agent that is on its way to the front.
    pub(in super::super) fn hold_words(&mut self, view: View, words: Words) {
        if let Some(job) = &mut self.project_actions.opening {
            // Notes that were sent before and still wait are among these: all
            // that wait in a workspace go together.
            let again = |sent: &Words| sent.files.iter().any(|before| words.files.iter().any(|now| now.place == before.place));
            if job.words.iter().any(again) {
                job.words.retain(|sent| !again(sent));
                job.untype();
            }
            job.bytes += words.text.len();
            job.held.push(Input::Paste(words.text.clone()));
            // Words held before for the same Agent go too, and so do theirs.
            job.words.push(words);
            view.request_frame();
        }
    }

    /// Words for the chat on its way, in its field as if pasted there:
    /// the person reads them and sends them.
    pub(in super::super) fn hold_pasted(&mut self, view: View, text: String) {
        if let Some(job) = &mut self.project_actions.opening {
            job.bytes += text.len();
            job.held.push(Input::Paste(text));
            view.request_frame();
        }
    }

    pub(in super::super) fn waiting_for_prompt(&self) -> bool {
        self.project_actions.opening.as_ref().is_some_and(|job| job.blank_until.is_some())
    }

    /// What was sent to an agent that slept goes on by itself, whatever the
    /// person does meanwhile. Returned while it waits on.
    fn tend(&mut self, view: View, mut job: Opening) -> Option<Opening> {
        let id = job.wakes?;
        let why = if job.route.retired() {
            "Disconnected".to_owned()
        } else if !self.connection.same(&job.route) || job.route.stale() || !self.told {
            return Some(job);
        } else if self.bar.as_ref().is_some_and(|bar| bar.terminal_facts(id).is_none()) {
            self.taken_back(view, &job);
            return None;
        } else if let Err(why) = self.wakes_for(id) {
            why
        } else {
            // The window has the screens of the tab in front alone: behind
            // another one it waits until its own is there again.
            let Some(index) = self.panes.iter().position(|pane| pane.id == id) else {
                job.more_time(view);
                return Some(job);
            };
            let (over, takes) = {
                let live = lock(&self.panes[index].live);
                (live.over(), live.accepting().is_some())
            };
            if over {
                // Of a tab that is closed its Pane may tell first.
                if self.bar.as_ref().and_then(|bar| bar.terminal_facts(id)).is_some_and(|facts| facts.exited.is_none()) {
                    return Some(job);
                }
                "Program ended".to_owned()
            } else if Instant::now() >= job.deadline && !job.asks() {
                TIMED_OUT.to_owned()
            } else if !takes {
                return Some(job);
            } else if self.bar.as_ref().and_then(|bar| self.talks.shows(&self.connection, bar, id)) == Some(true) {
                if !self.talks.made(&self.connection, id) || !self.talks.ready(&self.connection, id) {
                    return Some(job);
                }
                self.words_for_chat(view, &mut job, id)?.to_owned()
            } else {
                match self.before_field(view, &mut job, index) {
                    Ok(true) => return Some(job),
                    Ok(false) => {
                        self.give_words(view, job, index);
                        return None;
                    }
                    Err(why) => why,
                }
            }
        };
        let says = job.not_sent(view, &why);
        self.toast_failed(view, says);
        None
    }

    /// Whether the agent of the Pane at `index` is still to have its field, or
    /// a new shell its prompt; what is typed meanwhile where it asks something
    /// goes there. Or why it did not wake.
    fn before_field(&mut self, view: View, job: &mut Opening, index: usize) -> Result<bool, String> {
        let id = self.panes[index].id;
        if job.wakes.is_some() && self.wakes_for(id)? {
            // As long as its old field stands, nothing of what it shows was
            // written since it woke.
            let screen = &lock(&self.panes[index].live).screen;
            let agent = self.bar.as_ref().and_then(|bar| bar.terminal_facts(id)).and_then(|facts| crate::agents::Agent::offered(facts.agent()));
            if agent.is_some_and(|agent| crate::chat::field_begins(screen, agent).is_some()) {
                job.slept = screen.rows();
            }
            return Ok(true);
        }
        if !job.awaiting_prompt(view, &self.panes[index], self.bar.as_ref()) {
            return Ok(false);
        }
        // Who is asked something takes as long as they need.
        if job.asks() {
            job.more_time(view);
        }
        for input in job.answer() {
            self.panes[index].queue(input);
        }
        Ok(true)
    }

    fn give_words(&mut self, view: View, job: Opening, index: usize) {
        let mut given = handing::Given::default();
        for words in &job.words {
            given.add(words.given());
        }
        self.write_words_for_agent(view, index, job.held, None, given);
    }

    /// Words for the agent of a chat go in its field as `hand` gives them to
    /// a chat that is open, whatever is in front of it; what they hold leaves
    /// only once they are there. Those it did not take stay, and why is said.
    fn words_for_chat(&mut self, view: View, job: &mut Opening, id: u32) -> Option<&'static str> {
        let (mut given, mut refused) = (handing::Given::default(), None);
        for words in std::mem::take(&mut job.words) {
            if let Some(at) = job.held.iter().position(|input| matches!(input, Input::Paste(text) if *text == words.text)) {
                job.held.remove(at);
            }
            match self.talks.paste_now(&self.connection, id, words.text.clone()) {
                Ok(()) => given.add(words.given()),
                Err(why) => {
                    refused = refused.or(Some(why.words()));
                    job.words.push(words);
                }
            }
        }
        self.handed(view, given);
        refused
    }

    pub(in super::super) fn settle_opening(&mut self, view: View) {
        for job in std::mem::take(&mut self.project_actions.waiting) {
            // The window that has its Terminal gives it the words.
            if let Some(there) = job.wakes.and_then(|id| self.window_with(job.route.name(), id)) {
                let gives = windows::Word::Do(Box::new(move |there: &mut Viewer, view| there.join_waiting(view, vec![job])));
                if let Err(windows::Word::Do(gives)) = windows::tell(there, gives) {
                    gives(self, view);
                }
                continue;
            }
            let waits = self.tend(view, job);
            self.project_actions.waiting.extend(waits);
        }
        let Some(mut job) = self.project_actions.opening.take() else {
            return;
        };
        if job.since.elapsed() < SHOW_AFTER * 2 {
            view.request_frame();
        }
        if !self.connection.same(&job.route) {
            self.aside(view, job);
            view.request_frame();
            return;
        }
        let Some(back) = self.give_opening(view, job) else { return };
        job = back;
        // One that is still being made says itself what a lost connection
        // did to it: the card comes back with its words and files.
        // As long as its steps are told, it may take as long as it takes.
        if job.start.is_some_and(|id| self.starting.making(id) && (Instant::now() < job.deadline || self.starting.tells(id))) && !job.route.retired() {
            self.project_actions.opening = Some(job);
            return;
        }
        let here = !job.route.remote();
        if job.route.retired() || job.route.stale() || job.interruptions != job.route.interruptions() || here && job.route.says_why_not().is_some() {
            let (nothing, waits) = (job.loses_nothing(), job.for_sleeper());
            self.aside(view, job);
            match (nothing, waits) {
                (true, true) => {}
                // What is the matter is said where this was, or the tab is in
                // the list in a moment.
                (true, false) if here => {
                    if !self.pressed_unreached(view) {
                        self.toast_failed(view, UNCONFIRMED.to_owned());
                    }
                }
                (true, false) => self.opening_failed(view, "Disconnected"),
                (false, _) => self.opening_failed(view, "Disconnected · input discarded"),
            }
            return;
        }
        if Instant::now() >= job.deadline && !job.asks() {
            // Said over all, it leaves the keys to the Terminal, where its
            // agent may ask in a way that nobody can tell.
            if job.for_sleeper() && !job.typed() {
                self.aside(view, job);
                return;
            }
            // A chat whose program never said it is one has its Terminal in
            // front, and nothing was typed for it.
            let there = matches!(job.launch, Launch::Opened(id) if self.panes.get(self.focused).is_some_and(|p| p.id == id && lock(&p.live).accepting().is_some()));
            if (job.chat || job.place.is_some()) && job.held.is_empty() && there {
                view.request_frame();
                return;
            }
            let says = job.not_sent(view, TIMED_OUT);
            self.opening_failed(view, &says);
            return;
        }
        if job.awaiting_focus() {
            self.project_actions.opening = Some(job);
            return;
        }
        let focus = self.bar.as_ref().and_then(Bar::focus);
        let target = match &job.launch {
            Launch::Restoring(shortcut) => {
                if job.from.is_some() && !job.expected(focus) {
                    self.opening_left(view, job);
                    return;
                }
                if self.wait_for_selection(*shortcut) {
                    job.from = focus;
                    self.project_actions.opening = Some(job);
                    return;
                }
                self.open_from_selection(view, *shortcut);
                if let Some(next) = &mut self.project_actions.opening {
                    #[cfg(target_os = "linux")]
                    {
                        next.previous_paste = job.previous_paste;
                    }
                    next.held = job.held;
                    next.words = job.words;
                    next.running = job.running;
                    next.wakes = job.wakes;
                    next.bytes = job.bytes;
                    next.deadline = job.deadline;
                }
                return;
            }
            Launch::Opened(id) => *id,
            Launch::Sent { result, .. } => match result.try_recv() {
                Ok(Ok(id)) => {
                    if let Some(updates) = job.update.take() {
                        self.updates.entry(job.route.name().to_owned()).or_default().follow(id, updates, Instant::now());
                    }
                    if let Some((workspace, _)) = job.into.take()
                        && let Some(bar) = &mut self.bar
                    {
                        bar.opened(id, &workspace);
                        view.request_frame();
                    }
                    job.launch = Launch::Opened(id);
                    self.fall_opened(&job.route, id);
                    let Some(back) = self.give_opening(view, job) else { return };
                    job = back;
                    self.leave_document();
                    // With no previous terminal the sidebar already displays
                    // the first row, but the Core still needs an explicit focus.
                    if (job.expected(focus) || job.from.is_none() && focus == Some(id))
                        && self.requests.send((Request::Focus { id }, None)).is_err()
                    {
                        self.opening_failed(view, "Could not select new terminal.");
                        return;
                    }
                    // A chat somebody wrote in meanwhile stays.
                    if let Some(run) = job.instead_of.take().filter(|&run| run != id && !self.talks.touched(&job.route, run)) {
                        let _ = self.requests.send((Request::Close { id: run, helpers: false }, None));
                    }
                    id
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.project_actions.opening = Some(job);
                    return;
                }
                Ok(Err(reason)) => return self.opening_failed(view, &reason),
                Err(mpsc::TryRecvError::Disconnected) => {
                    return self.opening_failed(view, "Could not confirm terminal.");
                }
            },
        };
        // Its program is over already, as an action's that fails at once, or
        // its tab was closed before it came: nothing is waited for, and
        // nothing takes what was typed. What is typed next is for the
        // Terminal in front.
        // While its computer is away there is no list to say either.
        let there = self.bar.as_ref().map(|bar| bar.has_terminal(target) && !bar.closes(target));
        let over = if self.panes.get(self.focused).is_some_and(|p| p.id == target && lock(&p.live).over()) {
            Some("Program ended · input discarded")
        } else if job.listed && there == Some(false) {
            Some("Terminal closed · input discarded")
        } else {
            None
        };
        if let Some(why) = over {
            let nothing = job.loses_nothing();
            let job = self.aside(view, job);
            if nothing {
                view.request_frame();
            } else {
                let says = job.not_sent(view, why);
                self.opening_failed(view, &says);
            }
            return;
        }
        job.listed |= there == Some(true);
        if self
            .panes
            .get(self.focused)
            .is_some_and(|p| p.id == target && lock(&p.live).accepting().is_some())
        {
            // An open reply and its focus can reach the sidebar separately.
            // If that looked like a selection from another device, the pane
            // is following its old grid. This launch was requested here.
            // Fit it before the first line, just as for a local tab click.
            self.panes[self.focused].reclaim_size();
            // GTK reads the clipboard asynchronously. Keep the request
            // under the same deadline and route as typed input until the
            // provider finishes. Never adopt an older paste.
            #[cfg(target_os = "linux")]
            if view.pending_paste().is_some_and(|ticket| Some(ticket) != job.previous_paste) {
                self.project_actions.opening = Some(job);
                return;
            }
            // A chat takes what was typed for it as it takes what is typed
            // now, in its field: the program in its Terminal reads none of
            // it, and Return there sends what was written. Words handed to a
            // new agent go there too, as a paste: a long text a file of its
            // own where the chat can attach one (0.29, as `hand` gives them
            // to a chat that is open).
            // One started here waits until its program said it is a chat;
            // one shown as its Terminal gets it as a Terminal does.
            let form = self.bar.as_ref().and_then(|bar| self.talks.shows(&self.connection, bar, target));
            let shows = form == Some(true);
            if shows || job.chat && form.is_none() {
                // Its view is made at the end of the turn it shows in; words
                // for its agent wait until its field takes them, and what is
                // looked for in it until its messages are there.
                let waits = !job.words.is_empty() || job.place.is_some();
                if !shows || !self.talks.made(&self.connection, target) || waits && !self.talks.ready(&self.connection, target) {
                    self.project_actions.opening = Some(job);
                    if shows {
                        view.waker().wake();
                    }
                    return;
                }
                let place = job.place.take().filter(|_| job.held.is_empty());
                let refused = self.words_for_chat(view, &mut job, target);
                for input in std::mem::take(&mut job.held) {
                    let event = match input {
                        Input::Keys(bytes) => Event::Text(String::from_utf8_lossy(&bytes).into_owned()),
                        Input::Paste(text) => Event::Paste(text),
                        Input::Physical(key) => Event::Key(key),
                    };
                    self.chat_input(view, &event);
                }
                if let Some(why) = refused {
                    let says = job.not_sent(view, why);
                    self.opening_failed(view, &says);
                }
                if let Some(place) = place {
                    self.find_place(view, place);
                }
                view.request_frame();
                return;
            }
            match self.before_field(view, &mut job, self.focused) {
                Ok(false) => {}
                Ok(true) => {
                    self.project_actions.opening = Some(job);
                    return;
                }
                Err(why) => {
                    let says = job.not_sent(view, &why);
                    return self.opening_failed(view, &says);
                }
            }
            let place = job.place.take().filter(|_| job.held.is_empty());
            if job.words.is_empty() {
                if job.held.iter().any(Input::multiline_paste) {
                    self.paste_batch(view, self.focused, job.held, None, None);
                } else {
                    for input in job.held {
                        self.panes[self.focused].queue(input);
                    }
                }
            } else {
                self.give_words(view, job, self.focused);
            }
            if let Some(place) = place {
                self.find_place(view, place);
            }
            view.request_frame();
        } else if job.expected(focus) || focus == Some(target) {
            self.project_actions.opening = Some(job);
            // What comes in front at the Core stays out of a window that opened
            // plain: what was opened from it is gone to here, once it is listed.
            if there == Some(true) && self.bar.as_ref().is_some_and(|bar| bar.plain) {
                self.look_at(view, target);
            }
        } else {
            self.opening_left(view, job);
        }
    }

    /// What the line at the foot is about, where that is no failure: what is
    /// being opened, or what waits for the agent of the Terminal in front.
    fn told_of(&self) -> Option<&Opening> {
        let waits = || self.waits_here().filter(|_| !self.opening()).map(|at| &self.project_actions.waiting[at]);
        self.project_actions.opening.as_ref().or_else(waits)
    }

    /// Where the Terminal that opened is in another window, as one in a
    /// folder of work that has its own, that window goes on with it: it has
    /// what was typed for it meanwhile, and comes forward. Else it comes
    /// back.
    fn give_opening(&mut self, view: View, mut job: Opening) -> Option<Opening> {
        let Launch::Opened(id) = job.launch else { return Some(job) };
        let computer = job.route.name().to_owned();
        let Some(there) = self.window_with(&computer, id) else { return Some(job) };
        self.lead(view, there, &computer, move |there, view| {
            let route = there.connection.clone();
            (job.interruptions, job.from) = (route.interruptions(), there.bar.as_ref().and_then(Bar::focus));
            #[cfg(target_os = "linux")]
            {
                job.previous_paste = view.pending_paste();
            }
            job.route = route.clone();
            there.put_aside(view);
            there.project_actions.opening = Some(job);
            there.visit_terminal(view, &route, id);
        });
        None
    }

    /// What is said of it, and whether something went wrong.
    fn opening_says(&self) -> (String, bool) {
        if let Some(reason) = &self.project_actions.failure {
            let room = f64::from(self.main_workspace().width) / self.glyphs.scale - 24. - 84.;
            // Who is to choose how to go on has to know all of it.
            let choose = self.project_actions.recover.any();
            return (sentences(reason, |words| choose || Style::Tab.wide(words) <= room).into(), true);
        }
        if let Some((says, _)) = self.given.says() {
            return (says, false);
        }
        let Some(job) = self.told_of() else {
            let host = self.fleet.connecting_to().unwrap_or_default();
            let there = host == self.connection.name() && !self.connection.stale();
            let called = match host {
                "local" if cfg!(target_os = "macos") => "this Mac",
                "local" => "this computer",
                name => name,
            };
            return (if there { "Reading the projects…".into() } else { format!("Connecting to {called}…") }, false);
        };
        if job.asks() {
            return (format!("Answer {} first. What you sent goes in then.", job.label), false);
        }
        if let Some(says) = self.steps_say() {
            return (says, false);
        }
        let verb = if job.start.is_some() { "Starting" } else { "Opening" };
        let what = if job.for_sleeper() && !job.typed() { "sent" } else { "typed" };
        let says = if job.held.is_empty() { format!("{verb} {}…", job.label) } else { format!("What you {what} goes to {}", job.label) };
        (says, false)
    }

    /// A label near the foot of what is in front, and its lines; at its head
    /// where an agent asks at the foot, whose answers it would hide. And whether
    /// what can be pressed stands under the words: in a narrow window there is
    /// no room beside them in which they could say why.
    fn opening_area(&self, says: &str) -> (Rect, Vec<String>, bool) {
        let gap = (self.glyphs.scale * 6.).round() as i32;
        let button = (self.beside_failure().map(|(_, width)| width + gap).sum::<i32>() - gap).max(0);
        // The words begin at 34 and end 38 before "Esc", or 12 before the
        // first button, the last of which stands 48 from the end.
        let beside = if button > 0 { 34. + 12. + 48. } else { 84. };
        // One whose steps are told has them under its line, which is one then.
        if let Some(area) = self.steps_area() {
            let room = area.width - (self.glyphs.scale * beside).round() as i32;
            return (area, crate::app::tasks_page::lines_of(says, Style::Tab, room, 1, self.glyphs.scale), false);
        }
        let (mut area, mut lines) = self.said_at_foot(says, (self.glyphs.scale * beside).round() as i32 + button, HIGH);
        let under = button > 0 && lines.len() > 2;
        if under {
            (area, lines) = self.said_at_foot(says, (self.glyphs.scale * 84.).round() as i32, HIGH + UNDER);
        }
        let low = self.told_of().is_some_and(|job| job.asks() && job.question.as_ref().is_some_and(|asked| asked.low));
        let y = if low { self.main_workspace().y + (self.glyphs.scale * 16.).round() as i32 } else { area.y };
        (Rect { y, ..area }, lines, under)
    }

    pub(in super::super) fn describe_opening(&self, rows: &mut String) {
        if let Some(text) = self.connection.identity_notice() {
            rows.push_str(&format!("keeper unverified {text}\nkeeper-card {}\n", self.identity_area(&text).0));
        }
        if !self.opening_told() {
            return;
        }
        let state = match self.told_of() {
            _ if self.project_actions.failure.is_some() => "failed",
            _ if let Some((_, held)) = self.given.says() => if held { "holding" } else { "waiting" },
            Some(job) if job.asks() => "asks",
            Some(job) if job.question.is_some() => "written",
            Some(job) if job.held.is_empty() => "waiting",
            Some(_) => "holding",
            None => "connecting",
        };
        let (says, _) = self.opening_says();
        rows.push_str(&format!("opening {state} {} {says}\n", self.opening_area(&says).0));
        self.describe_steps(rows);
        for (what, button) in self.beside_buttons() {
            rows.push_str(&format!("button opening-{} {button} {}\n", what.name(), what.words()));
        }
    }

    /// Its card, no wider than what it says, and its lines.
    fn identity_area(&self, text: &str) -> (Rect, Vec<String>) {
        let scale = self.glyphs.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let wide = (Style::Tab.wide(text) * scale).ceil() as i32 + px(24.);
        let width = wide.min(self.main_workspace().width - px(24.)).min(px(610.)).max(0);
        let lines = crate::app::tasks_page::lines_of(text, Style::Tab, width - px(24.), 8, scale);
        (self.at_foot(width, px(16.) + px(18.) * lines.len() as i32), lines)
    }

    pub(in super::super) fn draw_identity_notice(&self, marks: &mut Vec<Mark<'_>>, text: &str) {
        let scale = self.glyphs.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let (area, lines) = self.identity_area(text);
        card::small(area, 10., scale, &self.theme, marks);
        let mut p = Paint { marks, scale };
        for (i, line) in lines.iter().enumerate() {
            let at = Rect { x: area.x + px(12.), y: area.y + px(8.) + i as i32 * px(18.), width: area.width - px(24.), height: px(18.) };
            p.text(at, line, Style::Tab, Align::Start, self.theme.chrome.label);
        }
    }

    pub(in super::super) fn draw_opening(&self, marks: &mut Vec<Mark<'_>>) {
        // A Terminal opens in less time than it takes to read this.
        let slow = self.given.slow(SHOW_AFTER) && self.told_of().is_none_or(|job| !job.held.is_empty() || job.since.elapsed() >= SHOW_AFTER);
        if !self.opening_told() || !slow && self.project_actions.failure.is_none() {
            return;
        }
        let chrome = self.theme.chrome;
        let (says, wrong) = self.opening_says();
        let (area, lines, under) = self.opening_area(&says);
        card::small(area, 10., self.glyphs.scale, &self.theme, marks);
        let mut p = Paint { marks, scale: self.glyphs.scale };
        let area = Rect { height: p.px(HIGH), ..area };
        let (icon, ink) = if wrong {
            (Icon::Problem, chrome.status[4])
        } else if self.told_of().is_some_and(Opening::asks) {
            (Icon::Question, chrome.status[2])
        } else {
            (Icon::Spinner(self.bar.as_ref().map_or(0, Bar::step)), self.theme.accent())
        };
        p.sized(Rect { x: area.x + p.px(12.), width: p.px(14.), ..area }, icon, 14., ink);
        let x = area.x + p.px(34.);
        let end = area.x + area.width - p.px(12.);
        p.text(Rect { x: end - p.px(30.), width: p.px(30.), ..area }, "Esc", Style::Note, Align::End, chrome.tertiary);
        let buttons = self.beside_buttons();
        let to = buttons.last().filter(|_| !under).map_or(end - p.px(34.), |(_, button)| button.x - p.px(12.));
        for (n, line) in lines.iter().enumerate() {
            p.text(Rect { x, y: area.y + p.px(super::super::link::LINE) * n as i32, width: to - x, ..area }, line, Style::Tab, Align::Start, chrome.label);
        }
        for (what, button) in buttons {
            crate::app::look::button(&mut p, button, what.words(), None, crate::app::look::Kind::Plain, crate::app::look::State::REST, &self.theme);
        }
        self.draw_steps(&mut p);
    }
}

fn is_escape(event: &Event) -> bool {
    matches!(event, Event::Key(k) if k.kind == Some(KeyKind::Down) && k.code == ESCAPE)
}

/// Whether a command goes on from what is being opened, or from why
/// something was not: every one but those of the window's own look.
fn leaves_opening(event: &Event) -> bool {
    matches!(event, Event::Command(n) if !matches!(Command::numbered(*n),
        Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::ToggleSidebar)))
}

/// Whether a request starts a chat: its program is `chat:` and the agent.
pub(in super::super) fn starts_chat(request: &Request) -> bool {
    matches!(request, Request::Open { argv, .. } | Request::WorkspaceProgram { argv, .. } if argv.first().is_some_and(|word| word.starts_with("chat:")))
}

/// As many of its sentences as there is room for, the first in any case.
fn sentences(says: &str, fits: impl Fn(&str) -> bool) -> &str {
    let mut shorter = says.rmatch_indices(". ").map(|(end, _)| &says[..=end]);
    let mut words = says;
    while !fits(words)
        && let Some(less) = shorter.next()
    {
        words = less;
    }
    words
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_has_no_room_goes_by_the_sentence() {
        let says = "This folder moved. Check it on this computer. Then open it again.";
        let within = |room: usize| super::sentences(says, |words| words.len() <= room);
        assert_eq!(within(100), says);
        assert_eq!(within(60), "This folder moved. Check it on this computer.");
        assert_eq!((within(20), within(5)), ("This folder moved.", "This folder moved."));
        assert_eq!(super::sentences("No room at all", |_| false), "No room at all");
    }
}
