//! The Welcome page in the window: what it is told of the computer in
//! front, and what it asks the window to do. It lies over the window like
//! the Agents page; the cards it opens (Computers, the skill's question,
//! a folder) come over it, and it is there again once they go.
use super::*;
use crate::agents::Agent;
use crate::app::new_tab::Told;
use crate::updates::{Entry, Kind, State};
use crate::app::welcome::{self, Alerts, Found, Is, Now, Outcome, Step, Welcome, catalogue, state};

/// How long a row says that its install begins before the computer told it.
const BEGUN: Duration = Duration::from_secs(3);

pub(super) struct WelcomeCard {
    page: Welcome,
    /// What its file says now, as last written.
    saved: state::State,
    /// Its jobs were started: a card made before the window had its view
    /// starts them at the first wake.
    started: bool,
    conversations: Option<crate::app::conversations::Conversations>,
    adding: Option<mpsc::Receiver<Result<usize, String>>>,
    /// The agents whose install's Terminal was open at the last look.
    installing: Vec<Agent>,
    /// The install its computer was just asked to keep, until it tells it.
    begun: Option<(Agent, Instant)>,
    /// Put away while an install it started runs in front: it comes back
    /// when that ends, or where its Terminal never opened.
    aside: bool,
    /// The install asked for, until its Terminal is seen, with the
    /// Terminals there were before it.
    pending: Option<(Agent, Instant, Vec<u32>)>,
    /// The profiles whose plans and versions were asked for.
    asked: Vec<String>,
    /// The skill's question was asked from it.
    hooked: bool,
    /// What a test's window shows of the system's alerts, which it never
    /// asks: a copy of Moonship run from elsewhere than its bundle has none.
    alerts: Option<Alerts>,
    fonts: Option<Vec<String>>,
}

/// Whether this start of the App is a person's first, which opens the
/// page: told before the window is made, taken as it is.
static FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(super) fn first_start(shows: bool) {
    FIRST.store(shows, std::sync::atomic::Ordering::Relaxed);
}

pub(super) fn at_first_start() -> Option<WelcomeCard> {
    FIRST.swap(false, std::sync::atomic::Ordering::Relaxed).then(|| WelcomeCard::new(Step::Agents))
}

impl WelcomeCard {
    pub(super) fn new(step: Step) -> WelcomeCard {
        let saved = state::path().map(|path| state::read(&path)).unwrap_or_default();
        WelcomeCard { page: Welcome::new(step, saved.clone()), saved, started: false, conversations: None, adding: None, installing: Vec::new(), begun: None, aside: false, pending: None, asked: Vec::new(), hooked: false, alerts: None, fonts: None }
    }
}

impl Viewer {
    /// Opens the page on `step`, or on its first; asked again from the
    /// menu, it goes.
    pub(super) fn open_welcome(&mut self, view: View, step: Option<Step>) {
        if !self.main() {
            return self.have_main(view, false, move |main, view| main.open_welcome(view, step));
        }
        if let Some(card) = &mut self.welcome {
            match step {
                Some(step) => {
                    card.page.go(step);
                    card.aside = false;
                }
                None if card.aside => card.aside = false,
                None => self.close_welcome(view),
            }
            view.request_frame();
            return;
        }
        self.agent_picker = None;
        self.agents_card = None;
        self.finding = None;
        self.screen = None;
        self.usage_popover = None;
        self.context = None;
        self.pressed = None;
        self.welcome = Some(WelcomeCard::new(step.unwrap_or(Step::Agents)));
        self.start_welcome(view);
        self.forget_pointer(view);
        view.request_frame();
    }

    /// Starts what the page reads beside the window.
    fn start_welcome(&mut self, view: View) {
        let able = self.bar.as_ref().is_none_or(|bar| bar.projects.conversations || !bar.projects.ready);
        let Some(card) = &mut self.welcome else { return };
        card.started = true;
        card.page.ask(&view.waker(), false);
        let waker = view.waker();
        card.conversations = Some(crate::app::conversations::Conversations::new(self.connection.clone(), able, move || waker.wake()));
        self.ask_welcome_profiles(view);
    }

    /// Asks the plans and versions of the profiles the page has not asked
    /// of yet: each agent as it is installed.
    fn ask_welcome_profiles(&mut self, view: View) {
        let Some(card) = &mut self.welcome else { return };
        let Some(profiles) = self.bar.as_ref().filter(|bar| bar.projects.ready).and_then(|bar| bar.projects.profiles.as_ref()) else { return };
        let ids: Vec<String> = profiles.iter().filter(|profile| profile.name.is_empty() && !card.asked.contains(&profile.id)).map(|profile| profile.id.clone()).collect();
        if ids.is_empty() {
            return;
        }
        card.asked.extend(ids.iter().cloned());
        self.connection.ask_usage(&ids, &view.waker(), false);
        self.connection.ask_versions(&ids, &view.waker(), false);
    }

    /// Puts the page away, never to show itself again.
    pub(super) fn close_welcome(&mut self, view: View) {
        let Some(mut card) = self.welcome.take() else { return };
        card.page.state.shown = state::Shown::Closed;
        self.keep_welcome(&mut card);
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// Writes its file where what it keeps changed.
    fn keep_welcome(&self, card: &mut WelcomeCard) {
        if card.page.state == card.saved {
            return;
        }
        if let Some(path) = state::path()
            && state::write(&path, &card.page.state).is_ok()
        {
            card.saved = card.page.state.clone();
        }
    }

    /// Whether the page shows and takes events. Settings, opened from it,
    /// takes its place: it is there again as they close.
    pub(super) fn welcome_in_front(&self) -> bool {
        self.screen.is_none() && self.welcome.as_ref().is_some_and(|card| !card.aside)
    }

    /// A card it opened, or one opened over it, comes first.
    fn welcome_covered(&self) -> bool {
        self.computers.is_some() || self.hooking.is_some() || self.screen.is_some() || self.finding.is_some() || self.starting.choosing() || self.notes.is_some() || self.confirmation.is_some()
    }

    /// Whether the computer in front runs installs itself, and is this one:
    /// the page has the others' lines to copy.
    fn keeps_installs(&self) -> bool {
        !self.connection.remote() && self.bar.as_ref().is_some_and(|bar| bar.projects.ready && bar.projects.updates)
    }

    /// The installs the computer in front keeps.
    fn kept_installs(&self) -> Vec<Entry> {
        let mut kept = self.bar.as_ref().map(|bar| crate::updates::read(bar.updates())).unwrap_or_default();
        kept.retain(|entry| entry.kind == Kind::Install);
        kept
    }

    /// Whether something on the page turns while it is looked at.
    pub(super) fn welcome_turns(&self) -> bool {
        self.welcome_in_front() && (self.welcome.as_ref().is_some_and(|card| card.begun.is_some()) || self.kept_installs().iter().any(|entry| !entry.state.over()))
    }

    /// The agents whose install's Terminal is open on the computer in front.
    fn installs_open(&self) -> Vec<Agent> {
        self.installs().into_iter().filter(|(_, _, open)| *open).map(|(_, agent, _)| agent).collect()
    }

    /// Every install's Terminal on the computer in front: its id, its
    /// agent and whether it still runs. One of a restore, which runs a
    /// shell under the install's name, is none.
    fn installs(&self) -> Vec<(u32, Agent, bool)> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let of = |name: &str| catalogue::CATALOGUE.iter().map(|entry| entry.agent).find(|agent| name.strip_prefix("Install ") == Some(agent.title()));
        bar.ids()
            .into_iter()
            .filter_map(|id| bar.terminal_facts(id).filter(|facts| catalogue::runs_installs(&facts.program)).and_then(|facts| Some((id, of(&facts.name)?, facts.exited.is_none() && facts.title != catalogue::ENDED))))
            .collect()
    }

    /// What the page shows of the computer in front.
    fn welcome_now(&self) -> Now<'_> {
        let bar = self.bar.as_ref();
        let ready = bar.is_some_and(|bar| bar.projects.ready);
        let profiles = bar.filter(|_| ready).and_then(|bar| bar.projects.profiles.as_ref());
        let installing = self.installs_open();
        let kept = self.kept_installs();
        let begun = self.welcome.as_ref().and_then(|card| card.begun).map(|(agent, _)| agent);
        let connection = &self.connection;
        let agents = catalogue::CATALOGUE
            .iter()
            .map(|entry| {
                let agent = entry.agent;
                let profile = profiles.and_then(|profiles| profiles.iter().find(|profile| profile.agent == agent && profile.name.is_empty()).or_else(|| profiles.iter().find(|profile| profile.agent == agent)));
                let mut found = Found { agent, is: Is::Missing, version: String::new(), plan: String::new(), at: String::new(), install: None };
                let install = kept.iter().find(|entry| entry.profile == agent.name());
                if let Some(entry) = install.filter(|entry| !entry.state.over()) {
                    (found.is, found.install) = (Is::Installing, Some(entry.clone()));
                    return found;
                }
                if begun == Some(agent) || installing.contains(&agent) {
                    found.is = Is::Installing;
                    return found;
                }
                let Some(profile) = profile else {
                    // A computer of before profiles tells its agents alone.
                    found.is = match (ready, profiles.is_some()) {
                        (false, _) => Is::Checking,
                        // Installed, and not listed yet.
                        (true, true) if install.is_some_and(|entry| entry.state == State::Done) => Is::Checking,
                        (true, true) => Is::Missing,
                        (true, false) if connection.available(agent) => Is::Ready,
                        (true, false) => Is::Missing,
                    };
                    found.install = install.filter(|entry| entry.state != State::Done).cloned();
                    return found;
                };
                if let Some(told) = connection.version(&profile.id) {
                    found.version = told.installed.clone();
                    found.at = welcome::shown_path(std::path::Path::new(&told.program));
                }
                found.is = match connection.reading(&profile.id) {
                    Some(Told::Problem(crate::usage::Problem::SignedOut)) => Is::SignedOut,
                    Some(Told::Problem(crate::usage::Problem::NotInstalled)) => Is::Missing,
                    Some(Told::Left(usage, _)) => {
                        found.plan = usage.plan.clone();
                        Is::Ready
                    }
                    Some(_) => Is::Ready,
                    None if connection.asking_usage(&profile.id) => Is::Checking,
                    None => Is::Ready,
                };
                // One that speaks ACP alone tells its sign-in only when it
                // starts, which this page does not do.
                if found.is == Is::Ready && matches!(agent, crate::agents::Agent::Acp(_)) {
                    found.is = Is::Found;
                }
                found
            })
            .collect();
        let alerts = self.welcome.as_ref().and_then(|card| card.alerts);
        let alerts = alerts.unwrap_or(match self.notifications.auth() {
            None => Alerts::Unavailable,
            Some(Auth::NotAsked) => Alerts::NotAsked,
            Some(Auth::Asking) => Alerts::Asking,
            Some(Auth::Granted) => Alerts::Granted,
            Some(Auth::Denied) => Alerts::Denied,
        });
        // The home folder, where a Terminal opens that was asked for no
        // project (an install's too), is none.
        let home = std::env::var("HOME").unwrap_or_default();
        let mut roots: Vec<&str> = bar.map(|bar| bar.projects.saved().map(|ws| ws.root.as_str()).filter(|root| home.is_empty() || root.trim_end_matches('/') != home.trim_end_matches('/')).collect()).unwrap_or_default();
        roots.sort_unstable();
        roots.dedup();
        let place = match connection.name() {
            "local" if cfg!(target_os = "macos") => "this Mac".to_owned(),
            "local" => "this computer".to_owned(),
            name => name.to_owned(),
        };
        Now {
            agents,
            listing: !ready,
            settings: &self.settings,
            remembered: self.remembered,
            alerts,
            projects: roots.len(),
            computers: self.fleet.machines(&self.connection).len(),
            here: !connection.remote(),
            keeps: self.keeps_installs(),
            turned: self.turned_step(),
            place,
        }
    }

    /// What came beside the window, and what changed under the page.
    fn welcome_woken(&mut self, view: View) {
        if self.welcome.as_ref().is_some_and(|card| !card.started) {
            self.start_welcome(view);
        }
        let Some(mut card) = self.welcome.take() else { return };
        if let Some(writes) = card.page.wake() {
            for (name, value) in writes {
                if self.write_setting(view, name, &value).is_err() {
                    break;
                }
            }
        }
        if let Some(reading) = &mut card.conversations
            && reading.poll()
        {
            let rows = match &reading.error {
                Some(why) => Err(why.clone()),
                None => Ok(reading.rows.clone()),
            };
            let known: Vec<String> = self.bar.as_ref().map(|bar| bar.projects.saved().flat_map(|ws| [ws.root.clone(), ws.folder.clone()]).collect()).unwrap_or_default();
            card.page.recent_from(rows, &known);
            card.conversations = None;
        }
        if let Some(adding) = &card.adding {
            match adding.try_recv() {
                Ok(answer) => {
                    card.adding = None;
                    card.page.adding = false;
                    if answer.is_ok() {
                        let ticked = std::mem::take(&mut card.page.ticked);
                        if let Some(Ok(recent)) = &mut card.page.recent {
                            recent.retain(|folder| !ticked.contains(&folder.folder));
                        }
                    }
                    card.page.added = Some(answer);
                    if let Some(bar) = &mut self.bar {
                        bar.projects.refresh();
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    card.adding = None;
                    card.page.adding = false;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        // An install ended: its agent is listed once the computer is asked
        // again, and the page comes back where it was put away for it.
        let mut open = self.installs_open();
        // What its computer keeps is told in the page's own rows.
        open.extend(self.kept_installs().iter().filter(|entry| !entry.state.over()).filter_map(|entry| Agent::offered(&entry.profile)));
        card.begun.take_if(|(agent, at)| open.contains(agent) || at.elapsed() > BEGUN);
        // One that ended before it was ever seen running, as an install
        // that fails at once does, brings the page back as well.
        let ended = card.pending.as_ref().is_some_and(|(agent, _, before)| self.installs().iter().any(|(id, of, running)| of == agent && !running && !before.contains(id)));
        let lost = card.pending.as_ref().is_some_and(|(agent, at, _)| !open.contains(agent) && at.elapsed() > Duration::from_secs(15));
        if card.pending.as_ref().is_some_and(|(agent, _, _)| open.contains(agent)) || lost || ended {
            card.pending = None;
        }
        if lost || ended || card.installing.iter().any(|agent| !open.contains(agent)) {
            if let Some(bar) = &mut self.bar {
                bar.projects.refresh();
            }
            if card.aside {
                card.aside = false;
                card.page.go(Step::Agents);
            }
        }
        card.installing = open;
        if card.hooked && self.hooking.is_none() {
            card.hooked = false;
            card.page.read_command_again(&view.waker());
        }
        self.keep_welcome(&mut card);
        self.welcome = Some(card);
        self.ask_welcome_profiles(view);
        view.request_frame();
    }

    /// Every event for what is in front, while the page shows.
    pub(super) fn welcome_input(&mut self, view: View, event: &Event) -> bool {
        if self.welcome.is_none() {
            return false;
        }
        if matches!(event, Event::Wake) {
            self.welcome_woken(view);
            return false;
        }
        if !self.welcome_in_front() || self.welcome_covered() {
            return false;
        }
        match event {
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::CloseTerminal | Command::Welcome) => {
                    self.close_welcome(view);
                    return true;
                }
                Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::Help | Command::Quit) | None => return false,
                // Anything else takes the window.
                Some(_) => {
                    self.close_welcome(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Scroll(_) => {}
            // Nothing is typed on it.
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Drop { .. } | Event::Copy => return true,
            _ => return false,
        }
        let Some(mut card) = self.welcome.take() else { return false };
        let (outcome, pointer) = {
            let now = self.welcome_now();
            let outcome = card.page.input(event, &now, self.size, self.glyphs.scale, &view.waker());
            let pointer = match event {
                Event::Mouse(mouse) => Some(card.page.pointer(&now, self.size, self.glyphs.scale, mouse.x, mouse.y)),
                _ => None,
            };
            (outcome, pointer)
        };
        if let Some(pointer) = pointer {
            self.pointer = pointer;
            native::set_pointer(pointer);
        }
        self.welcome = Some(card);
        view.request_frame();
        self.welcome_outcome(view, outcome);
        if let Some(mut card) = self.welcome.take() {
            self.keep_welcome(&mut card);
            self.welcome = Some(card);
        }
        true
    }

    fn welcome_outcome(&mut self, view: View, outcome: Outcome) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_welcome(view),
            Outcome::Install(agent) => self.install_agent(view, agent),
            Outcome::Answer(agent) => self.answer_install(view, agent),
            Outcome::Output(agent) => {
                let id = self.kept_installs().iter().find(|entry| entry.profile == agent.name()).map(|entry| entry.id);
                self.open_agents(view, crate::app::agents::Show::First);
                if let (Some(card), Some(id)) = (&mut self.agents_card, id) {
                    card.show_output(self.connection.name(), id, &view.waker());
                }
            }
            Outcome::SignIn(agent) => {
                let profile = self.bar.as_ref().and_then(|bar| bar.projects.profiles.as_ref()).and_then(|profiles| profiles.iter().find(|profile| profile.agent == agent && profile.name.is_empty()).cloned());
                if let Some(profile) = profile {
                    let computer = self.connection.name().to_owned();
                    self.close_welcome(view);
                    self.sign_in_on(view, &computer, &profile);
                }
            }
            Outcome::AgentsPage => self.open_agents(view, crate::app::agents::Show::First),
            Outcome::Write(name, value) => drop(self.write_setting(view, name, &value)),
            Outcome::FontMenu(under) => {
                let Some(card) = &mut self.welcome else { return };
                card.page.state.choose(Step::Look);
                let fonts = card.fonts.get_or_insert_with(|| {
                    let mut fonts = desktop::font::monospaced_families().unwrap_or_default();
                    fonts.retain(|font| !font.eq_ignore_ascii_case(settings::SYSTEM_FONT));
                    fonts.insert(0, settings::SYSTEM_FONT.to_owned());
                    fonts
                });
                let mut menu = super::menu::Menu::new();
                for font in fonts.iter() {
                    menu.choose(font.clone(), font.eq_ignore_ascii_case(&self.settings.font), super::menu::Offer::Setting("font", font.clone()));
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::AskAlerts => {
                // Asked of the system only now, as the person pressed for
                // it; a test's window only notes that it would be.
                if let Some(card) = self.welcome.as_mut().filter(|card| card.alerts.is_some()) {
                    card.alerts = Some(Alerts::Asking);
                }
                self.notifications.request_authorization();
                view.request_frame();
            }
            Outcome::AlertSettings => {
                if !self.control {
                    let address = format!("x-apple.systempreferences:com.apple.Notifications-Settings.extension?id={BUNDLE_ID}");
                    if let Ok(mut open) = std::process::Command::new("/usr/bin/open").arg(address).spawn() {
                        drop(std::thread::spawn(move || open.wait()));
                    }
                }
            }
            Outcome::Copy(text) => {
                if let Err(reason) = view.set_pasteboard_text(&text) {
                    eprintln!("moonship: cannot copy: {reason}");
                }
            }
            Outcome::InstallCommand => {
                let said = match (crate::beside::own(), std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute())) {
                    (Ok(exe), Some(home)) => welcome::command::install(exe, &home.join(".local").join("bin")).map(|file| file.display().to_string()),
                    _ => Err("There is no home folder to install the command in.".to_owned()),
                };
                if let Some(card) = &mut self.welcome {
                    card.page.command_said = Some(said);
                    card.page.read_command_again(&view.waker());
                }
            }
            Outcome::AddLine => {
                let Some(card) = &mut self.welcome else { return };
                let Some(command) = card.page.command().cloned() else { return };
                let Some(rc) = command.rc else { return };
                card.page.command_said = Some(welcome::command::add_line(&rc, &command.line).map(|()| rc.display().to_string()));
                card.page.read_command_again(&view.waker());
            }
            Outcome::Skill => {
                if let Some(card) = &mut self.welcome {
                    card.hooked = true;
                }
                self.ask_about_agents(view);
            }
            Outcome::OpenFolder => self.want_folder(view),
            Outcome::AddFolders(folders) => {
                let (tx, rx) = mpsc::channel();
                let (route, waker) = (self.connection.clone(), view.waker());
                let adding = std::thread::Builder::new().name("welcome-add".into()).spawn(move || {
                    let mut added = 0;
                    let mut why = None;
                    for folder in &folders {
                        match crate::app::projects::add(&route, folder) {
                            Ok(_) => added += 1,
                            Err(reason) => why = why.or(Some(reason)),
                        }
                    }
                    let answer = match (added, why) {
                        (0, Some(why)) => Err(why),
                        (added, _) => Ok(added),
                    };
                    if tx.send(answer).is_ok() {
                        waker.wake();
                    }
                });
                if let Some(card) = &mut self.welcome {
                    match adding {
                        Ok(_) => card.adding = Some(rx),
                        Err(_) => card.page.adding = false,
                    }
                }
            }
            // The form alone, over the page, which keeps its place.
            Outcome::AddComputer => self.add_computer_alone(view),
            Outcome::ConnectPhone => self.pair_phone(view),
        }
    }

    /// Opens the Terminal that installs `agent` by its makers' line, in
    /// front, where the person watches it; the page waits aside until it
    /// ends.
    ///
    /// Where the computer keeps its installs it is asked for one, and the
    /// page stays: its row tells how it goes.
    fn install_agent(&mut self, view: View, agent: Agent) {
        if self.keeps_installs() {
            let asked = Entry { kind: Kind::Install, profile: agent.name().to_owned(), title: agent.title().to_owned(), ..Entry::default() }.asked();
            if self.requests.send((Request::Updates(vec!["start".into(), asked]), None)).is_ok()
                && let Some(card) = &mut self.welcome
            {
                card.begun = Some((agent, Instant::now()));
                view.waker().wake_after(BEGUN + Duration::from_millis(5));
            }
            view.request_frame();
            return;
        }
        let before = self.installs().into_iter().map(|(id, _, _)| id).collect();
        if !self.open_install(view, agent) {
            return;
        }
        if let Some(card) = &mut self.welcome {
            card.aside = true;
            card.pending = Some((agent, Instant::now(), before));
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// Brings to the front the Terminal of an install that asks something,
    /// which nobody saw until now; the page waits aside until it ends.
    fn answer_install(&mut self, view: View, agent: Agent) {
        let Some(id) = self.kept_installs().iter().find(|entry| entry.profile == agent.name()).map(|entry| entry.id) else { return };
        let before = self.installs().into_iter().map(|(id, _, _)| id).collect();
        if !self.show_kept(view, id) {
            return;
        }
        if let Some(card) = &mut self.welcome {
            card.aside = true;
            card.pending = Some((agent, Instant::now(), before));
        }
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// Opens the Terminal that installs `agent` on this computer, with its
    /// makers' own line: Welcome's first step and the Agents page with no
    /// agent both. Whether it was asked for.
    pub(super) fn open_install(&mut self, view: View, agent: Agent) -> bool {
        if self.connection.remote() {
            return false;
        }
        self.set_aside();
        let (_, start, env) = self.connection.shell(&self.settings);
        let argv = vec![format!("{}{}", catalogue::INSTALL, agent.name())];
        let Some(request) = self.agent_request(None, argv, start, env) else { return false };
        let answer = self.begin_opening(view, format!("Install {}", agent.title()), false);
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
            return false;
        }
        true
    }

    /// The seam's `welcome alerts not-asked|asking|granted|denied|system`:
    /// what the page shows of the system's alerts in a test's window.
    pub(super) fn obey_welcome(&mut self, view: View, words: &[&str]) -> Result<(), String> {
        let card = self.welcome.as_mut().ok_or("the Welcome page is not open")?;
        match words {
            ["alerts", state] => {
                card.alerts = match *state {
                    "not-asked" => Some(Alerts::NotAsked),
                    "asking" => Some(Alerts::Asking),
                    "granted" => Some(Alerts::Granted),
                    "denied" => Some(Alerts::Denied),
                    "system" => None,
                    _ => return Err(format!("not a state of alerts: {state}")),
                };
            }
            _ => return Err("welcome alerts not-asked|asking|granted|denied|system".into()),
        }
        view.request_frame();
        Ok(())
    }

    pub(super) fn draw_welcome(&self, over: &mut Vec<Mark<'_>>) {
        let Some(card) = self.welcome.as_ref().filter(|_| self.welcome_in_front()) else { return };
        let now = self.welcome_now();
        card.page.draw(&now, self.size, self.glyphs.scale, &self.theme, over);
        // The skill's question, asked from it, stands over it.
        if let Some(hook) = &self.hooking {
            hook.question.draw(self.size, self.glyphs.scale, &self.theme, over);
        }
    }

    pub(super) fn describe_welcome(&self) -> String {
        let Some(card) = self.welcome.as_ref().filter(|_| self.welcome_in_front()) else { return String::new() };
        let now = self.welcome_now();
        card.page.describe(&now, self.size, self.glyphs.scale)
    }
}
