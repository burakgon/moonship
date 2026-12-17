//! A launch reply names the terminal. The layout and screen arrive separately.
//! Before all three agree, input may go to neither the previous terminal nor an
//! intervening one. Never move it across a connection interruption.
use super::*;
use crate::app::{
    card::{self, Paint},
    icons::Icon,
    projects,
};
use super::handing::Words;
use pane::Input;

const INPUT_WAIT: Duration = Duration::from_secs(3);
const OPEN_WAIT: Duration = Duration::from_secs(15);
/// A workspace takes longer: its branch is fetched and its files are written
/// first.
const START_WAIT: Duration = Duration::from_secs(180);
const START_INPUT_WAIT: Duration = Duration::from_secs(20);
/// From when on it is worth telling that something is being opened.
const SHOW_AFTER: Duration = Duration::from_millis(300);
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
    Session,
    Tab,
    Split(u32),
}

pub(in super::super) struct LegacySession {
    pub home_id: Option<String>,
    pub reuse_empty: bool,
    pub can_rename: bool,
    pub known: std::collections::HashSet<String>,
    pub used: std::collections::HashSet<String>,
}

fn run_legacy_session(route: &Connection, plan: LegacySession) -> Result<u32, String> {
    let mut used = plan.used;
    let (id, reuse_empty, created) = match plan.home_id {
        Some(id) => (id, plan.reuse_empty, false),
        None => {
            let (ws, listed) = projects::add_home(route, &plan.known)?;
            used = listed.iter().filter(|r| r.folder == ws.folder).map(|r| r.name.to_lowercase()).collect();
            let was_new = !plan.known.contains(&ws.id);
            (ws.id, ws.terminals.is_empty() && !ws.git, was_new)
        }
    };
    let body = if reuse_empty {
        if created && plan.can_rename && !used.contains("session 1") {
            let _ = projects::request(route, &["rename", &id, "Session 1"]);
        }
        projects::request(route, &["open", &id])?
    } else {
        let mut last = crate::projects::NAME_USED.to_owned();
        let mut reply = None;
        for name in (1..=4096)
            .map(|n| format!("Session {n}"))
            .filter(|name| !used.contains(&name.to_lowercase()))
            .take(20)
        {
            match projects::request(route, &["share", &id, &name]) {
                Ok(body) => {
                    reply = Some(body);
                    break;
                }
                Err(reason) if reason == crate::projects::NAME_USED => last = reason,
                Err(reason) => return Err(reason),
            }
        }
        reply.ok_or(last)?
    };
    projects::read(&body)
        .and_then(|v| projects::number(&body, v.get("terminal")?))
        .ok_or_else(|| "Check this computer before opening a new session.".to_owned())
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
    /// not the shell that starts it.
    words: Option<Words>,
}

impl Opening {
    fn limit_input(&mut self, view: View) {
        let wait = if self.start.is_some() && !matches!(self.launch, Launch::Opened(_)) { START_INPUT_WAIT } else { INPUT_WAIT };
        self.deadline = self.deadline.min(Instant::now() + wait);
        view.waker().wake_after(wait + Duration::from_millis(1));
    }

    // A login shell can attach before its editor disables kernel echo.
    // Release type-ahead when it draws a prompt, enables bracketed paste,
    // or enters its alternate screen. Bound the wait for a silent shell.
    // Only the actual terminal mode can authorize a multiline paste.
    fn awaiting_prompt(&mut self, view: View, pane: &pane::Pane, bar: Option<&Bar>) -> bool {
        if self.words.is_some() {
            let facts = bar.and_then(|bar| bar.terminal_facts(pane.id));
            return facts.is_none_or(|facts| facts.status.is_empty()) || !lock(&pane.live).screen.modes().bracketed_paste;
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
        focus == self.from
            || self
                .earlier
                .iter()
                .any(|f| matches!(f, EarlierFocus::Selected(id) if Some(*id) == focus))
    }
}

impl Viewer {
    pub(in super::super) fn opening(&self) -> bool {
        // On a fresh profile the project list can arrive after the user
        // entered Settings or opened a picker. Let the first shell finish
        // behind that screen without taking its text, shortcuts or IME.
        if self.blocking_dialog() {
            return false;
        }
        self.project_actions.opening.is_some()
            || self.project_actions.failure.is_some()
            || self.fleet.connecting_to().is_some()
    }

    // A shortcut can arrive before the first restored layout. Resolving
    // it against the empty window would open a shell in the home folder.
    pub(in super::super) fn open_from_selection(&mut self, view: View, shortcut: Shortcut) {
        if self.wait_for_selection(shortcut) {
            self.track_opening(view, "restored workspace".into(), Launch::Restoring(shortcut));
            return;
        }
        match shortcut {
            Shortcut::Session => self.new_session(view),
            Shortcut::Tab => self.new_tab(view),
            Shortcut::Split(side) => self.new_pane(view, side),
        }
    }

    fn wait_for_selection(&self, shortcut: Shortcut) -> bool {
        self.bar.as_ref().is_some_and(|bar| {
            !self.told
                || (matches!(shortcut, Shortcut::Tab | Shortcut::Session)
                    && !bar.projects.ready
                    && bar.projects.busy())
        })
    }

    fn track_opening(&mut self, view: View, label: String, launch: Launch) {
        let interruptions = self.connection.interruptions();
        let earlier = self
            .project_actions
            .opening
            .take()
            .or_else(|| self.project_actions.pressed_launch.take())
            .filter(|job| {
                self.connection.same(&job.route) && job.interruptions == interruptions && Instant::now() < job.deadline
            })
            .map(Opening::superseded)
            .unwrap_or_default();
        self.project_actions.opening = Some(Opening {
            route: self.connection.clone(),
            interruptions,
            label,
            start: None,
            from: self.bar.as_ref().and_then(Bar::focus),
            launch,
            earlier,
            since: Instant::now(),
            deadline: Instant::now() + OPEN_WAIT,
            blank_until: None,
            #[cfg(target_os = "linux")]
            previous_paste: view.pending_paste(),
            held: Vec::new(),
            bytes: 0,
            words: None,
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

    fn begin_opening(&mut self, view: View, label: String, selects: bool) -> mpsc::Sender<Result<u32, String>> {
        let (tx, result) = mpsc::channel();
        self.track_opening(view, label, Launch::Sent { result, selects });
        tx
    }

    pub(in super::super) fn start_terminal(&mut self, view: View, request: Request, name: Option<&'static str>) {
        let label = name.unwrap_or(match &request {
            Request::Helper { .. } => "helper",
            Request::Beside { .. } => "split",
            _ => "terminal",
        });
        let selects = matches!(request, Request::Beside { .. } | Request::Helper { focus: true, .. });
        let answer = self.begin_opening(view, label.into(), selects);
        if self
            .requests
            .send((request, Some(Asker::Opened(answer, name))))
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

    /// Whether the window waits for a start to go there.
    pub(in super::super) fn waits_for(&self, start: u64) -> bool {
        self.project_actions.opening.as_ref().is_some_and(|job| job.start == Some(start))
    }

    pub(in super::super) fn stop_waiting(&mut self, view: View) {
        self.project_actions.opening = None;
        view.request_frame();
    }

    pub(in super::super) fn open_workspace_tab(&mut self, view: View, id: String) {
        self.open_workspace_tab_in(view, id, None);
    }

    pub(in super::super) fn open_workspace_tab_in(&mut self, view: View, id: String, cwd: Option<String>) {
        let route = self.connection.clone();
        let label = self
            .bar
            .as_ref()
            .and_then(|bar| bar.projects.workspaces.iter().find(|ws| ws.id == id))
            .map(|ws| {
                let shown = self.bar.as_ref().map_or(ws.name.as_str(), |bar| bar.display_name(ws));
                if shown.is_empty() || shown == ws.project || self.bar.as_ref().is_some_and(|bar| bar.is_session_ws(ws)) {
                    shown.to_owned()
                } else {
                    format!("{} · {shown}", ws.project)
                }
            })
            .unwrap_or_else(|| "terminal".into());
        let tx = self.begin_opening(view, label, false);
        let waker = view.waker();
        if std::thread::Builder::new()
            .name("open-project".into())
            .spawn(move || {
                let r = match cwd.as_deref() {
                    Some(dir) if !dir.is_empty() => projects::request(&route, &["open", &id, "--cwd", dir]),
                    _ => projects::request(&route, &["open", &id]),
                }
                .and_then(|body| {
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

    /// Starts a new numbered Session on the active computer via `projects session`,
    /// preserving type-ahead while the shell starts.
    pub(in super::super) fn open_session_tab(&mut self, view: View, cwd: Option<String>) {
        let route = self.connection.clone();
        let tx = self.begin_opening(view, "session".into(), false);
        let waker = view.waker();
        if std::thread::Builder::new()
            .name("open-session".into())
            .spawn(move || {
                let r = match cwd.as_deref() {
                    Some(dir) if !dir.is_empty() => projects::request(&route, &["session", "--cwd", dir]),
                    _ => projects::request(&route, &["session"]),
                }
                .and_then(|body| {
                    projects::read(&body)
                        .and_then(|v| projects::number(&body, v.get("terminal")?))
                        .ok_or_else(|| "Check this computer before opening a new session.".to_owned())
                });
                if tx.send(r).is_ok() {
                    waker.wake();
                }
            })
            .is_err()
        {
            self.opening_failed(view, "Could not open session.");
        }
    }

    /// Fallback for 0.16–0.22 remote computers that support `sharedWorkspaces`
    /// but predate `projects session` and `--cwd`.
    pub(in super::super) fn open_legacy_session(&mut self, view: View, plan: LegacySession) {
        let route = self.connection.clone();
        let tx = self.begin_opening(view, "session".into(), false);
        let waker = view.waker();
        if std::thread::Builder::new()
            .name("open-legacy-session".into())
            .spawn(move || {
                let r = run_legacy_session(&route, plan);
                if tx.send(r).is_ok() {
                    waker.wake();
                }
            })
            .is_err()
        {
            self.opening_failed(view, "Could not open session.");
        }
    }

    // Even the *next* Return may submit a draft that belongs to the old shell.
    // Leave the guard in place until the user acknowledges or navigates.
    pub(in super::super) fn opening_failed(&mut self, view: View, message: &str) {
        #[cfg(target_os = "linux")]
        view.cancel_paste();
        self.project_actions.opening = None;
        self.project_actions.failure = Some(message.chars().filter(|c| !c.is_control()).take(512).collect());
        view.request_frame();
    }

    pub(in super::super) fn opening_input(&mut self, view: View, event: &Event) -> bool {
        let press = matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down);
        if press || matches!(event, Event::Focus(false) | Event::Close | Event::Command(_)) {
            self.project_actions.pressed_launch = None;
        }
        if !self.opening() {
            return false;
        }
        if self.project_actions.opening.is_some()
            && matches!(event, Event::Command(n) if matches!(Command::numbered(*n),
                Some(Command::NewSession | Command::NewTerminal | Command::NewPaneRight | Command::NewPaneBelow)))
        {
            // Let begin_opening replace the pending launch, preserving
            // any focus changes that are already in flight.
            return false;
        }
        let escape = matches!(event, Event::Key(k) if k.kind == Some(KeyKind::Down) && k.code == ESCAPE);
        let command = matches!(event, Event::Command(n) if !matches!(Command::numbered(*n),
            Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::ToggleSidebar)));
        if escape || command || press || matches!(event, Event::Close) {
            let clicked_notice = matches!(event, Event::Mouse(m) if self.opening_area().contains(m.x, m.y));
            self.fleet.cancel_visit();
            let pending = self.project_actions.opening.take();
            if press
                && !clicked_notice
                && let Some(mut job) = pending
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
        let Some(job) = &mut self.project_actions.opening else {
            return false;
        };
        if matches!(event, Event::Focus(false) | Event::Visible(false)) && !job.held.is_empty() {
            self.opening_failed(view, "Window left · input discarded");
            return false;
        }
        let input = match event {
            Event::Text(text) => Input::Keys(text.as_bytes().to_vec()),
            Event::Paste(text) => Input::Paste(text.clone()),
            Event::Key(key) => {
                // Releasing the shortcut that created the tab isn't typing.
                if job.held.is_empty() && key.kind != Some(KeyKind::Down) {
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

    /// Words for the Agent that is on its way to the front.
    pub(in super::super) fn hold_words(&mut self, view: View, words: Words) {
        if let Some(job) = &mut self.project_actions.opening {
            job.bytes += words.text.len();
            job.held.push(Input::Paste(words.text.clone()));
            job.words = Some(words);
            view.request_frame();
        }
    }

    pub(in super::super) fn waiting_for_prompt(&self) -> bool {
        self.project_actions.opening.as_ref().is_some_and(|job| job.blank_until.is_some())
    }

    pub(in super::super) fn settle_opening(&mut self, view: View) {
        let Some(mut job) = self.project_actions.opening.take() else {
            return;
        };
        if job.since.elapsed() < SHOW_AFTER * 2 {
            view.request_frame();
        }
        if !self.connection.same(&job.route) {
            view.request_frame();
            return;
        }
        // One that is still being made says itself what a lost connection
        // did to it: the card comes back with its words and files.
        if job.start.is_some_and(|id| self.starting.making(id)) && !job.route.retired() && Instant::now() < job.deadline {
            self.project_actions.opening = Some(job);
            return;
        }
        if job.route.retired() || job.route.stale() || job.interruptions != job.route.interruptions() {
            self.opening_failed(view, "Disconnected · input discarded");
            return;
        }
        if Instant::now() >= job.deadline {
            self.opening_failed(view, "Timed out · check terminal before retrying");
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
                    self.opening_failed(view, "Focus changed · input discarded");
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
                    next.bytes = job.bytes;
                    next.deadline = job.deadline;
                }
                return;
            }
            Launch::Opened(id) => *id,
            Launch::Sent { result, .. } => match result.try_recv() {
                Ok(Ok(id)) => {
                    job.launch = Launch::Opened(id);
                    self.leave_document();
                    // With no previous terminal the sidebar already displays
                    // the first row, but the Core still needs an explicit focus.
                    if (job.expected(focus) || job.from.is_none() && focus == Some(id))
                        && self.requests.send((Request::Focus { id }, None)).is_err()
                    {
                        self.opening_failed(view, "Could not select new terminal.");
                        return;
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
            if job.awaiting_prompt(view, &self.panes[self.focused], self.bar.as_ref()) {
                self.project_actions.opening = Some(job);
                return;
            }
            let notes = job.words.and_then(|words| words.notes);
            if job.held.iter().any(Input::multiline_paste) {
                self.paste_batch(view, self.focused, job.held, None);
                if let Some(origin) = notes {
                    self.words_given(&origin);
                }
            } else {
                for input in job.held {
                    self.panes[self.focused].queue(input);
                }
            }
            view.request_frame();
        } else if job.expected(focus) || focus == Some(target) {
            self.project_actions.opening = Some(job);
        } else {
            self.opening_failed(view, "Focus changed · input discarded");
        }
    }

    /// What is said of it, and whether something went wrong.
    fn opening_says(&self) -> (String, bool) {
        if let Some(reason) = &self.project_actions.failure {
            let room = f64::from(self.main_workspace().width) / self.glyphs.scale - 24. - 84.;
            return (sentences(reason, |words| Style::Tab.wide(words) <= room).into(), true);
        }
        let Some(job) = &self.project_actions.opening else {
            let host = self.fleet.connecting_to().unwrap_or_default();
            return (format!("Connecting to {host}…"), false);
        };
        let verb = if job.start.is_some() { "Starting" } else { "Opening" };
        let says = if job.held.is_empty() { format!("{verb} {}…", job.label) } else { format!("What you typed goes to {}", job.label) };
        (says, false)
    }

    /// A label near the foot of what is in front.
    fn opening_area(&self) -> Rect {
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        let main = self.main_workspace();
        let wide = (Style::Tab.wide(&self.opening_says().0) * self.glyphs.scale).ceil() as i32 + px(84.);
        let width = wide.min(main.width - px(24.)).max(0);
        let height = px(34.);
        Rect { x: main.x + (main.width - width) / 2, y: main.y + main.height - height - px(16.), width, height }
    }

    pub(in super::super) fn describe_opening(&self, rows: &mut String) {
        if !self.opening() {
            return;
        }
        let state = match &self.project_actions.opening {
            _ if self.project_actions.failure.is_some() => "failed",
            Some(job) if job.held.is_empty() => "waiting",
            Some(_) => "holding",
            None => "connecting",
        };
        rows.push_str(&format!("opening {state} {} {}\n", self.opening_area(), self.opening_says().0));
    }

    pub(in super::super) fn draw_opening(&self, marks: &mut Vec<Mark<'_>>) {
        // A Terminal opens in less time than it takes to read this.
        let slow = self.project_actions.opening.as_ref().is_none_or(|job| !job.held.is_empty() || job.since.elapsed() >= SHOW_AFTER);
        if !self.opening() || !slow && self.project_actions.failure.is_none() {
            return;
        }
        let chrome = self.theme.chrome;
        let (says, wrong) = self.opening_says();
        let area = self.opening_area();
        card::small(area, 10., self.glyphs.scale, &self.theme, marks);
        let mut p = Paint { marks, scale: self.glyphs.scale };
        let (icon, ink) = if wrong {
            (Icon::Problem, chrome.status[4])
        } else {
            (Icon::Spinner(self.bar.as_ref().map_or(0, Bar::step)), self.theme.accent())
        };
        p.sized(Rect { x: area.x + p.px(12.), width: p.px(14.), ..area }, icon, 14., ink);
        let x = area.x + p.px(34.);
        let end = area.x + area.width - p.px(12.);
        p.text(Rect { x: end - p.px(30.), width: p.px(30.), ..area }, "Esc", Style::Note, Align::End, chrome.tertiary);
        p.text(Rect { x, width: end - p.px(34.) - x, ..area }, &says, Style::Tab, Align::Start, chrome.label);
    }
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
