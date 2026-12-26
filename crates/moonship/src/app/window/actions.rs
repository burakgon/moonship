//! actions in the window: the button above the tabs and its menu, the keys
//! and Search that run a project's action in a Terminal tab named after it,
//! Restart and Stop while it runs, a failure handed to the workspace's
//! agent, the address of a server opened once it says it; and Open In,
//! which starts the person's own editor on a folder or a file. Nothing here
//! waits on the window's thread: what reads a Terminal, a computer or the
//! disk does so on a thread of its own and wakes the window with what it
//! found.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::actions::page::{Outcome, Page};
use crate::app::actions::{Action, State};
use crate::app::editors::{self, Found, Remote, Target};
use crate::app::projects::Workspace;
use crate::app::sidebar::Goes;
use std::collections::HashSet;

/// Where the editor used last is kept, by its place in the list Moonship
/// knows.
const FAVOURITE: &str = "MoonshipOpenInEditor";
/// How long the window looks for a server's address in what it prints.
const LOOKS_FOR: Duration = Duration::from_secs(180);

/// What a menu item of theirs does.
#[derive(Clone)]
pub(super) enum Act {
    /// Run an action in a workspace, by their ids.
    Run(String, String),
    Restart(String, String),
    Stop(u32),
    Hand(String, String),
    /// An address a running action said, to open beside its Terminal.
    Address(u32, String),
    Edit(Option<String>),
    /// Open a folder or a file in an editor, by its id.
    Editor(&'static str, Target),
    /// The menu of the other editors for it.
    Editors(Target),
    /// A choice of the Edit Actions page, and its value.
    Page(crate::app::actions::page::Choice, String),
}

/// What a thread of theirs found.
enum Done {
    /// The end of what a failed action printed, for its workspace's agent.
    /// `choose` offers the agents to give it to, also where one is at
    /// work.
    /// `of` is the name of the Terminal's computer: another has one of the
    /// same number.
    Output { of: String, terminal: u32, words: String, choose: bool },
    /// The address a server said, once, and whether its page opens.
    Address { of: String, terminal: u32, url: String, opens: bool },
    /// What a Terminal prints could not be read: its computer may only be
    /// out of reach for now.
    Unread { of: String, terminal: u32 },
    /// What a computer answered for the Edit Actions page; after a
    /// refusal, what it says now. `changes` where more than the list was
    /// asked for.
    /// `of` is that computer's name and the project's root there.
    Page { of: (String, String), answer: Result<String, String>, now: Option<String>, changes: bool },
    /// What went wrong, in words for the person.
    Said(String),
}

/// What a thread of theirs works on, by its computer: the answer is for the
/// window that has it.
enum About {
    Terminal(String, u32),
    /// The project at this root.
    Project(String, String),
    /// An editor that starts.
    Editor,
}

#[derive(Default)]
pub(super) struct Desk {
    /// This computer's editors, once found, and the look for them.
    found: Option<Found>,
    finding: Option<mpsc::Receiver<Found>>,
    /// The editor used last, by its id.
    favourite: Option<&'static str>,
    jobs: Vec<(About, mpsc::Receiver<Done>)>,
    /// The failed action in front, as its bar says it (0.31), and as the
    /// line over what it printed does where a port was in use.
    pub(super) failure: super::failure_bar::Failure,
    pub(super) port_line: super::port_line::PortLine,
    /// Runs this window started whose server's address it opens once said:
    /// by computer, workspace and action, until their Terminal is known.
    wanted: Vec<(String, String, String, Instant)>,
    /// Terminals whose address is looked for, or was, by their computers.
    watched: HashSet<(String, u32)>,
    /// The addresses running actions said, by their Terminals.
    addresses: HashMap<(String, u32), String>,
    /// The Edit Actions page, while it shows.
    pub(super) page: Option<crate::app::actions::page::Page>,
    /// The end of the page's last request to each computer, by its name: the
    /// next one there is worked out from what it left, and waits for it.
    asking: HashMap<String, mpsc::Receiver<String>>,
    /// The name and command of a new action typed in a project's page that
    /// closed before it was added, by the project's computer and root: the
    /// same folder can be a project on two.
    unadded: HashMap<(String, String), (String, String)>,
}

/// What goes to another window with its workspace: what threads work on for
/// it, the addresses of its servers, and with its project a new action not
/// added yet.
#[derive(Default)]
pub(super) struct Part {
    jobs: Vec<(About, mpsc::Receiver<Done>)>,
    port_line: super::port_line::PortLine,
    wanted: Vec<(String, String, String, Instant)>,
    watched: HashSet<(String, u32)>,
    addresses: HashMap<(String, u32), String>,
    unadded: HashMap<(String, String), (String, String)>,
}

impl Desk {
    pub(super) fn part(&mut self, route: &Connection, goes: &Goes) -> Part {
        let here = |computer: &str| computer == route.name();
        let about = |about: &About| match about {
            About::Terminal(of, id) => here(of) && goes.has(*id),
            About::Project(of, root) => here(of) && goes.project(root),
            About::Editor => goes.all(),
        };
        Part {
            jobs: self.jobs.extract_if(.., |(of, _)| about(of)).collect(),
            port_line: self.port_line.part(route, goes),
            wanted: self.wanted.extract_if(.., |(of, workspace, ..)| here(of) && goes.workspace(workspace)).collect(),
            watched: self.watched.extract_if(|(of, id)| here(of) && goes.has(*id)).collect(),
            addresses: self.addresses.extract_if(|(of, id), _| here(of) && goes.has(*id)).collect(),
            unadded: self.unadded.extract_if(|(of, root), _| here(of) && goes.project(root)).collect(),
        }
    }

    pub(super) fn join(&mut self, part: Part) {
        let Part { jobs, port_line, wanted, watched, addresses, unadded } = part;
        self.jobs.extend(jobs);
        self.port_line.join(port_line);
        self.wanted.extend(wanted);
        self.watched.extend(watched);
        self.addresses.extend(addresses);
        self.unadded.extend(unadded);
    }
}

impl Viewer {
    /// On each wake: the editors found, what threads answered, the runs
    /// whose address is wanted.
    pub(super) fn tend_actions(&mut self, view: View) {
        if self.desk.found.is_none() && self.desk.finding.is_none() {
            let (tx, rx) = mpsc::channel();
            let waker = view.waker();
            let spawned = std::thread::Builder::new().name("editors".into()).spawn(move || {
                if tx.send(editors::find()).is_ok() {
                    waker.wake();
                }
            });
            if spawned.is_ok() {
                self.desk.finding = Some(rx);
            }
        }
        if let Some(rx) = &self.desk.finding
            && let Ok(found) = rx.try_recv()
        {
            self.desk.finding = None;
            if self.desk.favourite.is_none() && !self.control {
                self.desk.favourite = native::remembered_number(FAVOURITE).filter(|n| n.is_finite() && *n >= 0.).and_then(|n| editors::id_at(n as usize));
            }
            self.desk.found = Some(found);
        }
        let name = self.front_editor().map(|editor| editor.name);
        if let Some(bar) = &mut self.bar
            && bar.editor != name
        {
            bar.set_editor(name);
            self.place();
            view.request_frame();
        }
        let mut done = vec![];
        self.desk.jobs.retain(|(_, rx)| match rx.try_recv() {
            Ok(answer) => {
                done.push(answer);
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        for answer in done {
            self.actions_done(view, answer);
        }
        self.watch_addresses(view);
    }

    fn actions_done(&mut self, view: View, done: Done) {
        match done {
            Done::Output { of, terminal, words, choose } => {
                if of == self.connection.name() && self.bar.as_ref().is_some_and(|bar| bar.terminal_facts(terminal).is_some()) {
                    if choose {
                        let running: Vec<u32> = self.agents_beside(terminal).into_iter().map(|(id, _)| id).collect();
                        self.offer_agents(view, &running, &super::handing::Words { text: words, notes: None, files: Vec::new() });
                    } else {
                        self.hand_failure(view, terminal, words);
                    }
                }
            }
            // With another computer in front it opens nothing: the action's
            // menu has it once its own is in front again.
            Done::Address { of, terminal, url, opens } => {
                let here = of == self.connection.name();
                self.desk.addresses.insert((of, terminal), url.clone());
                if here && opens {
                    self.address_said(view, terminal, &url);
                }
            }
            Done::Unread { of, terminal } => {
                self.desk.watched.remove(&(of, terminal));
            }
            Done::Page { of, answer, now, changes } => {
                if let Ok(body) = &answer
                    && self.desk.unadded.get(&of).is_some_and(|words| Page::holds(body, words))
                {
                    self.desk.unadded.remove(&of);
                }
                let here = of.0 == self.connection.name();
                if let Some(page) = self.desk.page.as_mut().filter(|page| here && page.root == of.1) {
                    let next = match answer {
                        Ok(body) => {
                            page.told(&body);
                            view.waker().wake_after(crate::app::card::SAVED_FOR + Duration::from_millis(5));
                            page.goes_on(self.size, self.glyphs.scale)
                        }
                        Err(message) => {
                            page.refused(message, now.as_deref());
                            Outcome::Stay
                        }
                    };
                    let menu = matches!(next, Outcome::Menu(..));
                    self.page_asks(view, next);
                    if menu {
                        self.page_asks(view, Outcome::Stay);
                    }
                } else if let Err(message) = answer
                    && changes
                {
                    // The page closed while its last change was on its way.
                    self.tell_failure(view, &message);
                }
                // What the list of projects says changed with it.
                if let Some(bar) = self.bar.as_mut().filter(|_| changes) {
                    bar.projects.refresh();
                }
                view.request_frame();
            }
            Done::Said(message) => self.tell_failure(view, &message),
        }
    }

    /// The editor the button opens the workspace in front with: the one
    /// used last where it reaches it, else the first that does.
    fn front_editor(&self) -> Option<&editors::Editor> {
        let found = self.desk.found.as_ref()?;
        let remote = self.connection.remote();
        if remote && self.connection.host().is_none() {
            return None;
        }
        let mut fits = found.for_target(true, remote);
        let favourite = self.desk.favourite.and_then(|id| found.by_id(id)).filter(|e| e.opens_folders() && (!remote || e.reaches()));
        favourite.or_else(|| fits.next())
    }

    pub(super) fn found_action(&self, workspace: &str, id: &str) -> Option<(Workspace, Action)> {
        let bar = self.bar.as_ref()?;
        let ws = bar.projects.find(workspace)?;
        let action = bar.projects.actions.as_ref()?.get(&ws.root)?.by_id(id)?;
        Some((ws.clone(), action.clone()))
    }

    /// The button: its action runs, or comes in front with Restart and
    /// Stop while it runs. With none, the page where they are added.
    pub(super) fn run_button(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let Some((ws, actions)) = bar.front_actions() else {
            if bar.workspace_in_front().is_some() && bar.projects.ready && bar.projects.actions.is_none() {
                self.opening_failed(view, "Update Moonship on this computer to run actions.");
            }
            return;
        };
        match actions.button() {
            Some(action) => {
                let (ws, action) = (ws.clone(), action.clone());
                self.run_action(view, ws, action);
            }
            None => self.open_actions_page(view, None),
        }
    }

    /// Runs an action in a workspace's folder, in a tab named after it: a
    /// run of it that ended gives its tab up once the new one is there. One
    /// running comes in front.
    pub(super) fn run_action(&mut self, view: View, ws: Workspace, action: Action) {
        let Some(bar) = &self.bar else { return };
        let state = bar.action_state(&ws, &action.id);
        if let State::Running(terminal) = state {
            self.set_aside();
            self.look_at(view, terminal);
            self.running_menu(view, &ws, &action, terminal);
            return;
        }
        self.start_action(view, &ws, &action);
        if let Some(old) = state.terminal() {
            self.desk.addresses.remove(&self.numbered(old));
            self.opening_instead_of(old, false);
        }
    }

    fn start_action(&mut self, view: View, ws: &Workspace, action: &Action) {
        let (_, _, env) = self.connection.shell(&self.settings);
        let request = Request::WorkspaceProgram { workspace: ws.id.clone(), argv: vec![action.word()], cwd: ws.folder.clone(), env };
        self.set_aside();
        let answer = self.begin_opening(view, action.name.clone(), false);
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
            return;
        }
        // The button says it at once; its computer keeps it too.
        if let Some(bar) = &mut self.bar
            && let Some(actions) = bar.projects.actions.as_mut().and_then(|all| all.get_mut(&ws.root))
            && !action.setup()
        {
            actions.last.clone_from(&action.id);
        }
        if action.opens {
            let of = self.connection.name();
            self.desk.wanted.retain(|(on, w, a, _)| !(on == of && *w == ws.id && *a == action.id));
            self.desk.wanted.push((of.to_owned(), ws.id.clone(), action.id.clone(), Instant::now()));
        }
    }

    /// Ends a run and starts it again, in the same place. It is ended
    /// first: a server gives up its port only then.
    fn restart_action(&mut self, view: View, workspace: &str, id: &str) {
        let Some((ws, action)) = self.found_action(workspace, id) else { return };
        let run = self.bar.as_ref().and_then(|bar| bar.action_state(&ws, id).terminal());
        if let Some(terminal) = run {
            let _ = self.requests.send((Request::Close { id: terminal, helpers: false }, None));
            self.desk.addresses.remove(&self.numbered(terminal));
        }
        self.start_action(view, &ws, &action);
        if let Some(terminal) = run {
            self.opening_instead_of(terminal, true);
        }
    }

    /// A Terminal of the computer in front, among those of every computer.
    pub(super) fn numbered(&self, terminal: u32) -> (String, u32) {
        (self.connection.name().to_owned(), terminal)
    }

    /// Control-C, as the person would type it: the command ends as it
    /// does then, and its tab says so.
    fn stop_action(&mut self, terminal: u32) {
        let _ = self.requests.send((Request::Write { id: terminal, bytes: vec![3] }, None));
    }

    /// What a press on a running action offers, under its button.
    fn running_menu(&mut self, view: View, ws: &Workspace, action: &Action, terminal: u32) {
        let mut menu = Menu::new();
        menu.add(format!("Restart {}", action.name), Offer::Act(Act::Restart(ws.id.clone(), action.id.clone())));
        menu.add(format!("Stop {}", action.name), Offer::Act(Act::Stop(terminal)));
        if let Some(url) = self.desk.addresses.get(&self.numbered(terminal)) {
            menu.rule();
            menu.add(format!("Open {}", url.split_once("://").map_or(url.as_str(), |(_, rest)| rest)), Offer::Act(Act::Address(terminal, url.clone())));
        }
        let under = self.actions_place(Button::Run);
        self.offer_at(view, menu, Some(under));
    }

    /// Where a menu of theirs opens: under its button, or at the strip's
    /// end where the window has no room for it.
    fn actions_place(&self, button: Button) -> Rect {
        let px = |n: f64| (n * self.glyphs.scale).round() as i32;
        let fallback = Rect { x: self.size.0 as i32 - px(240.), y: px(8.), width: 1, height: px(28.) };
        let Some(bar) = &self.bar else { return fallback };
        // Folded, both are the one "…".
        bar.place_of(button).or_else(|| bar.place_of(Button::Folded)).or_else(|| bar.place_of(Button::Panel)).unwrap_or(fallback)
    }

    /// The caret's menu: every action, the one the button runs ticked; a
    /// failure to hand to the agent; Stop and Restart of those that run;
    /// and Edit Actions.
    pub(super) fn actions_menu(&mut self, view: View) -> bool {
        let mut menu = Menu::new();
        if !self.action_items(&mut menu) {
            return false;
        }
        let under = self.actions_place(Button::Actions);
        self.offer_at(view, menu, Some(under));
        true
    }

    /// The one button both fold into in a narrow window: the actions'
    /// menu, then Open In's. A page in front alone has its own menu there
    /// too, first.
    pub(super) fn folded_menu(&mut self, view: View) -> bool {
        let mut menu = Menu::new();
        if let Some(key) = self.bar.as_ref().and_then(|bar| bar.page_folded()) {
            self.page_items(view, &mut menu, key);
            menu.rule();
        }
        self.action_items(&mut menu);
        if let Some(target) = self.front_target() {
            menu.rule();
            self.editor_items(&mut menu, target);
        }
        if menu.is_empty() {
            return false;
        }
        // It ends the strip, as a page's own "…" does.
        menu.end();
        let under = self.actions_place(Button::Folded);
        self.offer_at(view, menu, Some(under));
        true
    }

    /// The items of the caret's menu, where the workspace in front has
    /// actions.
    fn action_items(&self, menu: &mut Menu) -> bool {
        let Some(bar) = &self.bar else { return false };
        let Some((ws, actions)) = bar.front_actions() else { return false };
        let button = actions.button().map(|a| a.id.clone());
        let mut running = vec![];
        let mut failed = None;
        for action in actions.runnable() {
            let state = bar.action_state(ws, &action.id);
            let title = match state {
                State::Running(terminal) => {
                    running.push((action.clone(), terminal));
                    format!("{} · Running", action.name)
                }
                State::Failed(_, code) => format!("{} · Ended with {code}", action.name),
                _ => action.name.clone(),
            };
            if let State::Failed(..) = state
                && button.as_deref() == Some(action.id.as_str())
                && handable(action)
            {
                failed = Some(action.clone());
            }
            // Under its name, dim, what a press runs: also where the
            // repository's file brought it.
            let runs = cut_in_the_middle(action.command.lines().next().unwrap_or_default().trim(), COMMAND_SHOWN);
            menu.choose_with(&title, &runs, button.as_deref() == Some(action.id.as_str()), Offer::Act(Act::Run(ws.id.clone(), action.id.clone())));
            menu.code();
        }
        menu.rule();
        if let Some(action) = failed {
            menu.add(format!("Hand {}’s Failure to the Agent", action.name), Offer::Act(Act::Hand(ws.id.clone(), action.id.clone())));
        }
        for (action, terminal) in running {
            menu.add(format!("Restart {}", action.name), Offer::Act(Act::Restart(ws.id.clone(), action.id.clone())));
            menu.add(format!("Stop {}", action.name), Offer::Act(Act::Stop(terminal)));
        }
        menu.rule();
        self.plugin_items(menu);
        menu.add("Edit Actions…", Offer::Act(Act::Edit(None)));
        true
    }

    /// What a menu item of theirs does.
    pub(super) fn take_act(&mut self, view: View, act: Act) {
        match act {
            Act::Run(workspace, id) => {
                if let Some((ws, action)) = self.found_action(&workspace, &id) {
                    self.run_action(view, ws, action);
                }
            }
            Act::Restart(workspace, id) => self.restart_action(view, &workspace, &id),
            Act::Stop(terminal) => self.stop_action(terminal),
            Act::Hand(workspace, id) => self.read_failure(view, &workspace, &id, false),
            Act::Address(terminal, url) => self.open_link(view, Some(terminal), &url),
            Act::Edit(id) => self.open_actions_page(view, id),
            Act::Editor(id, target) => self.open_in(view, id, target),
            // Where Open In… was chosen, which may be far from the strip's
            // caret with the same editors.
            Act::Editors(target) => self.editors_menu(view, target, None),
            Act::Page(choice, value) => {
                if let Some(page) = &mut self.desk.page {
                    let asks = page.chosen(choice, &value);
                    self.page_asks(view, asks);
                }
            }
        }
    }

    /// The commands of the menu bar and their keys.
    pub(super) fn actions_command(&mut self, view: View, command: Command) {
        let keyed = match command {
            Command::RunAction => return self.run_button(view),
            Command::ActionsMenu => {
                if !self.actions_menu(view) {
                    self.opening_failed(view, "This workspace has no actions. File → Edit Actions… adds them.");
                }
                return;
            }
            Command::EditActions => return self.open_actions_page(view, None),
            Command::StopAction => {
                let running = self.front_runs().into_iter().find_map(|(_, state)| match state {
                    State::Running(terminal) => Some(terminal),
                    _ => None,
                });
                if let Some(terminal) = running {
                    self.stop_action(terminal);
                }
                return;
            }
            Command::HandFailure => {
                let failed = self.front_runs().into_iter().find(|(action, state)| matches!(state, State::Failed(..)) && handable(action));
                match failed {
                    Some((action, _)) => {
                        if let Some(ws) = self.bar.as_ref().and_then(Bar::workspace_in_front).map(|ws| ws.id.clone()) {
                            self.read_failure(view, &ws, &action.id, false);
                        }
                    }
                    None => self.opening_failed(view, "No test, lint or build of this workspace failed."),
                }
                return;
            }
            Command::OpenInEditor => return self.open_in_button(view),
            Command::OpenInMenu => {
                self.open_in_menu(view);
                return;
            }
            Command::Action1 => 1,
            Command::Action2 => 2,
            Command::Action3 => 3,
            Command::Action4 => 4,
            Command::Action5 => 5,
            Command::Action6 => 6,
            Command::Action7 => 7,
            Command::Action8 => 8,
            Command::Action9 => 9,
            _ => return,
        };
        let found = self.bar.as_ref().and_then(Bar::front_actions).and_then(|(ws, actions)| Some((ws.clone(), actions.keyed(keyed)?.clone())));
        if let Some((ws, action)) = found {
            self.run_action(view, ws, action);
        }
    }

    /// The actions of the workspace in front, the button's first, each
    /// with how it stands.
    fn front_runs(&self) -> Vec<(Action, State)> {
        let Some(bar) = &self.bar else { return vec![] };
        let Some((ws, actions)) = bar.front_actions() else { return vec![] };
        let first = actions.button().map(|a| a.id.clone());
        let mut runs: Vec<_> = actions.runnable().map(|a| (a.clone(), bar.action_state(ws, &a.id))).collect();
        runs.sort_by_key(|(a, _)| Some(&a.id) != first.as_ref());
        runs
    }

    /// Reads the end of what a failed action printed, off the window's
    /// thread, for its workspace's agent.
    pub(super) fn read_failure(&mut self, view: View, workspace: &str, id: &str, choose: bool) {
        let Some((ws, action)) = self.found_action(workspace, id) else { return };
        let Some(bar) = &self.bar else { return };
        let State::Failed(terminal, code) = bar.action_state(&ws, id) else {
            self.opening_failed(view, &format!("{} did not fail.", action.name));
            return;
        };
        let route = self.connection.clone();
        let about = About::Terminal(route.name().to_owned(), terminal);
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let spawned = std::thread::Builder::new().name("action-output".into()).spawn(move || {
            let done = match read_rows(&route, terminal, true) {
                Some(rows) => {
                    let output = crate::projects::actions::tail(&rows, 60);
                    Done::Output { of: route.name().to_owned(), terminal, words: crate::app::actions::failure_words(&action.name, &action.command, code, &output), choose }
                }
                None => Done::Said(format!("Could not read what {} printed.", action.name)),
            };
            if tx.send(done).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.desk.jobs.push((about, rx));
        }
    }

    /// Starts to look for the address of each run this window started
    /// that opens its address, once its Terminal is known; then for those of
    /// the other runs of the workspace in front, whose button and menu say
    /// them.
    fn watch_addresses(&mut self, view: View) {
        let now = Instant::now();
        let wanted = std::mem::take(&mut self.desk.wanted);
        for (of, workspace, id, since) in wanted {
            if now.duration_since(since) > Duration::from_secs(30) {
                continue;
            }
            if of != self.connection.name() {
                self.desk.wanted.push((of, workspace, id, since));
                continue;
            }
            let Some((ws, action)) = self.found_action(&workspace, &id) else { continue };
            let state = self.bar.as_ref().map_or(State::Idle, |bar| bar.action_state(&ws, &id));
            let State::Running(terminal) = state else {
                self.desk.wanted.push((of, workspace, id, since));
                continue;
            };
            if !self.desk.watched.insert((of.clone(), terminal)) {
                self.desk.wanted.push((of, workspace, id, since));
                continue;
            }
            self.look_for_address(view, terminal, &action, true);
        }
        let of = self.connection.name().to_owned();
        let others: Vec<(u32, Action)> = self.bar.as_ref().filter(|_| !self.connection.stale() && !self.connection.disconnected()).and_then(|bar| {
            let (ws, actions) = bar.front_actions()?;
            let runs = actions.runnable().filter_map(|action| match bar.action_state(ws, &action.id) {
                State::Running(terminal) => Some((terminal, action)),
                _ => None,
            });
            Some(runs.filter(|(terminal, _)| !self.desk.watched.contains(&(of.clone(), *terminal))).map(|(terminal, action)| (terminal, action.clone())).collect())
        }).unwrap_or_default();
        for (terminal, action) in others {
            self.desk.watched.insert((of.clone(), terminal));
            self.look_for_address(view, terminal, &action, false);
        }
        self.tell_listening(view, &of);
    }

    /// Looks for the address in what a running action prints, on a thread
    /// of its own. `opens` where its page opens as it is said: this window
    /// started that one just now. Another may have said it long ago.
    fn look_for_address(&mut self, view: View, terminal: u32, action: &Action, opens: bool) {
        let (route, command) = (self.connection.clone(), action.command.clone());
        let about = About::Terminal(route.name().to_owned(), terminal);
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let spawned = std::thread::Builder::new().name("action-address".into()).spawn(move || {
            let start = Instant::now();
            let mut look = 0u32;
            while start.elapsed() < LOOKS_FOR {
                let first = !opens && look == 0;
                if !first {
                    std::thread::sleep(Duration::from_millis(if look < 20 { 500 } else { 1500 }));
                }
                // Now and then the history too: a server that printed
                // much may have scrolled its address off.
                let Some(rows) = read_rows(&route, terminal, first || look % 6 == 5) else {
                    std::thread::sleep(Duration::from_secs(2));
                    if tx.send(Done::Unread { of: route.name().to_owned(), terminal }).is_ok() {
                        waker.wake();
                    }
                    return;
                };
                let shown = rows.join("\n");
                if let Some(url) = crate::projects::actions::address(crate::projects::actions::after_command(&shown, &command)) {
                    if tx.send(Done::Address { of: route.name().to_owned(), terminal, url, opens }).is_ok() {
                        waker.wake();
                    }
                    return;
                }
                look += 1;
            }
        });
        if spawned.is_ok() {
            self.desk.jobs.push((about, rx));
        }
    }

    /// Tells the button above the tabs the ports the servers of the
    /// computer in front said, and forgets what Terminals said that are
    /// gone: their numbers may come again.
    fn tell_listening(&mut self, view: View, of: &str) {
        let Some(bar) = self.bar.as_mut().filter(|bar| bar.projects.ready) else { return };
        let gone = |(name, terminal): &(String, u32)| name == of && bar.terminal_facts(*terminal).is_none();
        self.desk.watched.retain(|at| !gone(at));
        self.desk.addresses.retain(|at, _| !gone(at));
        self.desk.port_line.away.retain(|at| !gone(at));
        let ports = self.desk.addresses.iter().filter(|((name, _), _)| name == of).filter_map(|((_, terminal), url)| Some((*terminal, crate::projects::actions::port(url)?))).collect();
        if bar.set_listening(ports) {
            self.place();
            view.request_frame();
        }
    }

    /// The Terminals whose address is looked for, of every computer, and
    /// what those that said theirs said, for the window's seam.
    pub(super) fn describe_addresses(&self, rows: &mut String) {
        let mut watched: Vec<_> = self.desk.watched.iter().collect();
        watched.sort();
        for of in watched {
            let said = self.desk.addresses.get(of).map_or("looked for", String::as_str);
            rows.push_str(&format!("actions.address {}.{} 0 0 0 0 {said}\n", of.0, of.1));
        }
    }

    /// A server said its address: its page comes in front where its Terminal
    /// is in front still. Who went on to something else until then is left
    /// alone, and what they type goes where it went: the page waits beside
    /// its Terminal, and one of a computer whose browser is not used here in
    /// the action's menu.
    fn address_said(&mut self, view: View, terminal: u32, url: &str) {
        let there = self.bar.as_ref().is_some_and(|bar| bar.selection() == Some(terminal)) && !self.has_dialog() && !self.page_in_front();
        if there || !self.connection.remote() && !self.has_browser() {
            return self.open_link(view, Some(terminal), url);
        }
        if self.has_browser()
            && let Err(reason) = self.open_page(view, terminal, Some(url), sidebar::Opening::Agent { background: false })
        {
            eprintln!("moonship: {reason}");
        }
    }

    /// Hands words about a failure to the agent of the workspace of
    /// `terminal`, as a review's notes go: in its field, Return the
    /// person's.
    fn hand_failure(&mut self, view: View, terminal: u32, words: String) {
        self.ask_agent(view, terminal, super::handing::Words { text: words, notes: None, files: Vec::new() });
    }

    /// The folder of the workspace in front, or the file in front at its
    /// line.
    fn front_target(&self) -> Option<Target> {
        let bar = self.bar.as_ref()?;
        if let Some(target) = self.files.as_deref().and_then(|file| self.file_target(file)) {
            return Some(target);
        }
        bar.workspace_in_front().map(crate::app::projects::Workspace::whole).filter(|f| !f.is_empty()).map(Self::folder_target)
    }

    pub(super) fn open_in_button(&mut self, view: View) {
        let Some(editor) = self.front_editor().map(|editor| editor.id) else { return };
        if let Some(target) = self.front_target() {
            self.open_in(view, editor, target);
        }
    }

    /// The caret beside Open In: the other editors for what is in front.
    pub(super) fn open_in_menu(&mut self, view: View) -> bool {
        let Some(target) = self.front_target() else { return false };
        let under = self.actions_place(Button::Editors);
        self.editors_menu(view, target, Some(under));
        true
    }

    /// The editors that open `target` here, the one used last ticked.
    pub(super) fn editors_menu(&mut self, view: View, target: Target, under: Option<Rect>) {
        let Some(found) = &self.desk.found else { return };
        let remote = self.connection.remote();
        let favourite = self.front_editor().map(|editor| editor.id);
        let mut menu = Menu::new();
        for editor in found.for_target(target.folder, remote && self.connection.host().is_some()) {
            if remote && self.connection.host().is_none() {
                break;
            }
            menu.choose(editor.name, Some(editor.id) == favourite, Offer::Act(Act::Editor(editor.id, target.clone())));
        }
        if menu.is_empty() {
            self.opening_failed(view, if remote { "No editor here opens a folder of another computer: VS Code, Cursor and Zed do, over SSH." } else { "No editor was found on this computer." });
            return;
        }
        self.offer_at(view, menu, under);
    }

    /// The editor a file's or a folder's menu offers first: the one used
    /// last where it opens it, else the first that does; and whether
    /// others do too. None where no editor here reaches it.
    pub(super) fn editor_for(&self, folder: bool) -> Option<(&'static str, &'static str, bool)> {
        self.editor_beside(folder, false)
    }

    /// As `editor_for`, in a menu that shows the file where this computer
    /// shows files, where `reveals`: the file manager is not offered
    /// again as an editor beside it.
    pub(super) fn editor_beside(&self, folder: bool, reveals: bool) -> Option<(&'static str, &'static str, bool)> {
        let found = self.desk.found.as_ref()?;
        let remote = self.connection.remote();
        if remote && self.connection.host().is_none() {
            return None;
        }
        let offered = |e: &&crate::app::editors::Editor| !(reveals && e.id == "files");
        let favourite = self.desk.favourite.and_then(|id| found.by_id(id)).filter(|e| (!folder || e.opens_folders()) && (!remote || e.reaches())).filter(offered);
        let first = favourite.or_else(|| found.for_target(folder, remote).find(offered))?;
        Some((first.id, first.name, found.for_target(folder, remote).filter(offered).nth(1).is_some()))
    }

    /// The items a file's or a workspace's menu has: Open in the editor
    /// used last, and the menu of the others; beside the menu's Show in
    /// Finder, not the file manager again.
    pub(super) fn editor_items(&self, menu: &mut Menu, target: Target) {
        let reveals = menu.has(super::menu::REVEAL);
        let Some((id, name, more)) = self.editor_beside(target.folder, reveals) else { return };
        menu.add(format!("Open in {name}"), Offer::Act(Act::Editor(id, target.clone())));
        if more {
            menu.add("Open In…", Offer::Act(Act::Editors(target)));
        }
    }

    /// A changed file of the workspace in front, by the id of its repository
    /// and its name there, at a line.
    pub(super) fn target_in_front(&self, of: &str, path: &str, line: Option<u32>) -> Option<Target> {
        let folder = self.folder_of(of)?;
        let full = Path::new(&folder).join(path).to_str()?.to_owned();
        Some(Target { path: full, line, folder: false, root: Some(self.opens_with(folder)) })
    }

    /// The folder an editor opens a file of `folder` with: of a piece of work
    /// whose files go by repository all of it, as its row opens there.
    pub(super) fn opens_with(&self, folder: String) -> String {
        let work = self.bar.as_ref().and_then(Bar::workspace_in_front).filter(|ws| ws.by_repository() && !ws.main());
        work.map(|ws| ws.whole()).filter(|whole| Path::new(&folder).starts_with(whole)).map(str::to_owned).unwrap_or(folder)
    }

    /// A workspace's folder.
    pub(super) fn folder_target(folder: &str) -> Target {
        Target { path: folder.to_owned(), line: None, folder: true, root: Some(folder.to_owned()) }
    }

    /// An open file, at its line where it is the one in front.
    pub(super) fn file_target(&self, file: &crate::app::files::Files) -> Option<Target> {
        let (_, full) = file.places()?;
        let front = self.files.as_deref().is_some_and(|f| std::ptr::eq(f, file));
        let root = self.bar.as_ref().and_then(Bar::workspace_in_front).and_then(|ws| match ws.by_repository() {
            true => self.folder_of(&self.repository_at(&full)).map(|folder| self.opens_with(folder)),
            false => Some(ws.folder.clone()),
        });
        let root = root.filter(|f| !f.is_empty());
        Some(Target { path: full, line: if front { file.line_now().map(|l| l as u32) } else { None }, folder: false, root })
    }

    /// Starts an editor on a folder or a file, off the window's thread; it
    /// is the one used last from then on. A lab's window starts only the
    /// stand-ins it was given.
    pub(super) fn open_in(&mut self, view: View, id: &'static str, target: Target) {
        let Some(found) = &self.desk.found else { return };
        let Some(editor) = found.by_id(id).cloned() else { return };
        let opener = found.opener.clone();
        let remote = self.connection.remote();
        let host = if remote {
            match self.connection.host() {
                Some(host) => Some(host.name.clone()),
                None => return self.opening_failed(view, "This computer is not reached over SSH: open it on that computer."),
            }
        } else {
            None
        };
        self.desk.favourite = Some(id);
        if !self.control
            && let Some(place) = editors::place(id)
        {
            native::remember_number(FAVOURITE, Some(place as f64));
        }
        if self.control && std::env::var_os(editors::STAND_INS).is_none() {
            self.links_opened.push(format!("editor {id} {}", target.path));
            return;
        }
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        let spawned = std::thread::Builder::new().name("open-in".into()).spawn(move || {
            let remote = match host {
                Some(name) => match crate::bridge::reached_by(&name) {
                    Some((destination, port)) => Some(Remote { destination, port }),
                    None => {
                        let _ = tx.send(Done::Said(format!("Moonship does not know how {name} is reached.")));
                        waker.wake();
                        return;
                    }
                },
                None => None,
            };
            let started = editors::words(&editor, &target, remote.as_ref(), &opener)
                .ok_or_else(|| format!("{} does not open this.", editor.name))
                .and_then(|words| editors::start(&words).map_err(|reason| format!("Could not open {}: {reason}", editor.name)));
            if let Err(message) = started
                && tx.send(Done::Said(message)).is_ok()
            {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.desk.jobs.push((About::Editor, rx));
        }
        let name = self.front_editor().map(|editor| editor.name);
        if let Some(bar) = &mut self.bar
            && bar.editor != name
        {
            bar.set_editor(name);
            self.place();
            view.request_frame();
        }
    }

    /// Search's rows of actions: each of the workspace in front's, then
    /// those of the other workspaces of this computer.
    pub(super) fn action_runs(&self) -> Vec<crate::app::finder::Run> {
        let Some(bar) = &self.bar else { return vec![] };
        let Some(all) = &bar.projects.actions else { return vec![] };
        let front = bar.workspace_in_front().map(|ws| ws.id.clone());
        let mut runs = vec![];
        let mut workspaces: Vec<_> = bar.projects.saved().filter(|ws| ws.own).collect();
        workspaces.sort_by_key(|ws| Some(&ws.id) != front.as_ref());
        for ws in workspaces {
            let Some(actions) = all.get(&ws.root) else { continue };
            for action in actions.runnable() {
                runs.push(crate::app::finder::Run {
                    workspace: ws.id.clone(),
                    // A project's own folder goes by the project's name.
                    place: if ws.main() { ws.project.clone() } else { ws.name.clone() },
                    id: action.id.clone(),
                    name: action.name.clone(),
                    icon: action.glyph(),
                    front: Some(&ws.id) == front.as_ref(),
                });
            }
        }
        runs
    }

    /// Search chose one.
    pub(super) fn run_found(&mut self, view: View, workspace: &str, id: &str) {
        let computer = self.connection.name().to_owned();
        if let Some(there) = self.window_of(&computer, workspace) {
            let (workspace, id) = (workspace.to_owned(), id.to_owned());
            return self.lead(view, there, &computer, move |there, view| there.run_found(view, &workspace, &id));
        }
        match self.found_action(workspace, id) {
            Some((ws, action)) => self.run_action(view, ws, action),
            None => self.opening_failed(view, "This action is gone."),
        }
    }
}

impl Viewer {
    /// The Edit Actions sheet of the project in front, on the action of
    /// `id`; open, it goes there.
    pub(super) fn open_actions_page(&mut self, view: View, id: Option<String>) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.workspace_in_front() else {
            return self.opening_failed(view, "Open a workspace of a project to edit its actions.");
        };
        if bar.projects.ready && bar.projects.actions.is_none() {
            return self.opening_failed(view, "Update Moonship on this computer to keep actions.");
        }
        let (root, project) = (ws.root.clone(), ws.project.clone());
        view.request_frame();
        let chosen = id.map(crate::app::actions::page::Chosen::Action);
        self.show_actions_page(view, root, project, chosen);
    }

    /// The page of a project, on what is `chosen`: opened, or turned to it
    /// where it shows.
    pub(super) fn show_actions_page(&mut self, view: View, root: String, project: String, chosen: Option<crate::app::actions::page::Chosen>) {
        if let Some(page) = self.desk.page.as_mut().filter(|page| page.root == root) {
            let next = page.choose(chosen);
            return self.page_asks(view, next);
        }
        self.take_actions_page(view);
        self.agents_card = None;
        self.usage_popover = None;
        self.finding = None;
        let unadded = self.desk.unadded.get(&(self.connection.name().to_owned(), root.clone())).cloned();
        self.desk.page = Some(Page::new(root, project, chosen, unadded));
        self.pressed = None;
        self.forget_pointer(view);
        self.page_asks(view, Outcome::Ask(vec![vec![]]));
    }

    /// The page goes, whatever comes in front: what a field says is kept,
    /// and a new action not added yet is there when the page opens again.
    pub(super) fn take_actions_page(&mut self, view: View) -> Option<Page> {
        let kept = self.desk.page.as_mut()?.goes();
        self.page_asks(view, kept);
        let page = self.desk.page.take()?;
        let of = (self.connection.name().to_owned(), page.root.clone());
        match page.unadded() {
            Some(words) => self.desk.unadded.insert(of, words),
            None => self.desk.unadded.remove(&of),
        };
        if page.tipped {
            view.tool_tip(None);
        }
        Some(page)
    }

    pub(super) fn close_actions_page(&mut self, view: View) {
        let over = self.over_settings() == Some(setting_card::Over::Actions);
        if self.take_actions_page(view).is_some() {
            native::set_pointer(Pointer::Arrow);
            view.request_frame();
        }
        if over {
            self.back_to_settings(view, setting_card::Over::Actions);
        }
    }

    /// What the sheet wants done: its requests asked one after another on
    /// a thread of their own, the last answer the list it shows.
    pub(super) fn page_asks(&mut self, view: View, outcome: Outcome) {
        match outcome {
            // A repository's key the form shows is seen.
            Outcome::Stay => {
                let seeing = self.desk.page.as_mut().map_or(Outcome::Stay, Page::seeing);
                if matches!(seeing, Outcome::Ask(_)) {
                    self.page_asks(view, seeing);
                }
            }
            Outcome::Close => self.close_actions_page(view),
            asked @ (Outcome::Ask(_) | Outcome::Later(_)) => {
                let Some(page) = &mut self.desk.page else { return };
                page.asked();
                let root = page.root.clone();
                let changes = !matches!(&asked, Outcome::Ask(asks) if asks.iter().all(Vec::is_empty));
                let route = self.connection.clone();
                let (tx, rx) = mpsc::channel();
                let waker = view.waker();
                let (ends, end) = mpsc::channel();
                let of = (route.name().to_owned(), root.clone());
                let about = About::Project(of.0.clone(), of.1.clone());
                let before = self.desk.asking.insert(of.0.clone(), end);
                let spawned = std::thread::Builder::new().name("actions-page".into()).spawn(move || {
                    // Dropped with this thread, once it told the list it
                    // left, if any: the next request goes then.
                    let ends: mpsc::Sender<String> = ends;
                    let left = before.and_then(|before| before.recv().ok());
                    let asks = match asked {
                        Outcome::Ask(asks) => asks,
                        Outcome::Later(later) => later.asks(left.as_deref()),
                        _ => vec![],
                    };
                    if asks.is_empty() {
                        return;
                    }
                    let mut answer = Err("Nothing was asked.".to_owned());
                    for ask in asks {
                        let mut args = vec!["actions", root.as_str()];
                        args.extend(ask.iter().map(String::as_str));
                        answer = crate::app::projects::request(&route, &args).map_err(|reason| if reason == crate::projects::UNKNOWN { crate::app::projects::older(&route) } else { reason });
                        if answer.is_err() {
                            break;
                        }
                    }
                    // A refusal shows what the project says now.
                    let now = answer.is_err().then(|| crate::app::projects::request(&route, &["actions", root.as_str()]).ok()).flatten();
                    let left = answer.clone();
                    if tx.send(Done::Page { of, answer, now, changes }).is_ok() {
                        waker.wake();
                    }
                    if let Ok(left) = left {
                        let _ = ends.send(left);
                    }
                });
                if spawned.is_ok() {
                    self.desk.jobs.push((about, rx));
                } else {
                    page.refused("Could not ask this computer: try again.".into(), None);
                }
            }
            Outcome::Menu(choice, items, under) => {
                let mut menu = Menu::new();
                let more = choice == crate::app::actions::page::Choice::More;
                for (title, value, holds) in items {
                    let gone = more && value == "remove";
                    let offer = Offer::Act(Act::Page(choice, value));
                    if !more {
                        menu.choose(title, holds, offer);
                    } else if gone {
                        // The action goes: last, on its own.
                        menu.rule();
                        menu.add(title, offer);
                        menu.danger();
                    } else {
                        menu.add(title, offer);
                    }
                }
                self.offer_at(view, menu, Some(under));
                if more {
                    self.menu_to_end(under);
                }
            }
            Outcome::Setup => {
                // It is changed on the project's page in Settings, which
                // may lie under the sheet already.
                let Some(root) = self.desk.page.as_ref().map(|page| page.root.clone()) else { return };
                self.close_actions_page(view);
                let computer = self.connection.name().to_owned();
                self.open_project_tab(view, root, computer, "setup");
            }
        }
    }

    pub(super) fn actions_page_input(&mut self, view: View, event: &Event) -> bool {
        let Some(page) = &mut self.desk.page else { return false };
        match event {
            // Saved goes once its moment is over: the answer wakes the
            // window again then.
            Event::Wake => {
                view.request_frame();
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    page.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::CloseTerminal) => {
                    let outcome = page.close();
                    self.page_asks(view, outcome);
                    return true;
                }
                Some(Command::EditActions) => return true,
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) => {
                    self.close_actions_page(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        let outcome = page.input(view, event, self.size, self.glyphs.scale);
        // The tip of the icon under the pointer: ×, "…" and a tick.
        if let Event::Mouse(mouse) = event
            && mouse.kind == MouseKind::Moved
        {
            let tip = page.tip(self.size, self.glyphs.scale, mouse.x, mouse.y);
            if tip.is_some() || page.tipped {
                view.tool_tip(tip.as_deref());
            }
            page.tipped = tip.is_some();
        } else if matches!(event, Event::Left) && page.tipped {
            page.tipped = false;
            view.tool_tip(None);
        }
        self.page_asks(view, outcome);
        true
    }

    /// The sheet, where it stands among the cards; over Settings it is
    /// drawn after Settings' page, by `draw_over_settings`.
    pub(super) fn draw_actions_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if self.over_settings() != Some(setting_card::Over::Actions) {
            self.draw_actions_sheet(view, over);
        }
    }

    pub(super) fn draw_actions_sheet(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.desk.page
            && let Some(at) = page.draw(self.size, self.glyphs.scale, &self.theme, over)
        {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_actions_page(&self) -> String {
        self.desk.page.as_ref().map(|page| page.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}

/// Whether a failure of it is one an agent can fix from what it printed.
fn handable(action: &Action) -> bool {
    matches!(action.icon.as_str(), "test" | "lint" | "build")
}


/// What a Terminal shows, read on a connection of its own: its rows, with
/// those scrolled off when `history` is set. None once it is gone.
pub(super) fn read_rows(route: &Connection, terminal: u32, history: bool) -> Option<Vec<String>> {
    let mut stream = route.stream(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    crate::wire::send(&mut stream, &Request::Read { id: terminal, history }.encode()).ok()?;
    match Reply::decode(&crate::wire::receive(&mut stream, crate::wire::MAX_FRAME).ok()?)? {
        Reply::Screen { rows } => Some(rows),
        _ => None,
    }
}

/// The most of a command a menu shows under an action's name.
const COMMAND_SHOWN: usize = 48;

/// `text` in at most `most` characters: its start and its end, where the
/// words that tell commands apart are, with an ellipsis between.
fn cut_in_the_middle(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return text.to_owned();
    }
    let keep = most.saturating_sub(1);
    let head = keep.div_ceil(2);
    let tail = keep - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - tail).collect();
    format!("{}…{}", start.trim_end(), end.trim_start())
}
