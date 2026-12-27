//! A Plugin's screen of a project (ADR-0082): in the panel beside the
//! Terminals while the Plugins' side of it shows, and whole in the window's
//! middle. One reader asks that computer for the run while either stands,
//! and what is pressed on either is done by the word of the Plugin, which
//! that computer's Core resolves: an agent starts as a Chat in front, so
//! that what it does and asks is seen while the panel tells its steps.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::plugin_screen::{By, Outcome, PluginScreen};
use crate::plugins::progress::{Action, Does};

/// How often the run is asked for while a run goes on, and while none does.
const WORKING: Duration = Duration::from_millis(700);
const RESTING: Duration = Duration::from_secs(3);

/// The Plugin and the project a run is of.
type Key = (String, String);

#[derive(Default)]
pub(super) struct ScreenCard {
    /// The screen whole, in the window's middle.
    pub(super) page: Option<PluginScreen>,
    /// The screen in the panel.
    pub(super) side: Option<PluginScreen>,
    asking: Option<mpsc::Receiver<(Key, String)>>,
    asked: Option<Instant>,
    /// The address of a page asked for, to open once it is told.
    paging: Option<mpsc::Receiver<Result<String, String>>>,
    /// When the window is to wake for the next ask: one wake at a time.
    due: Option<Instant>,
}

impl ScreenCard {
    fn both(&mut self) -> impl Iterator<Item = &mut PluginScreen> {
        self.page.iter_mut().chain(self.side.iter_mut())
    }
}

impl Viewer {
    /// Opens Plugin `id`'s screen of the project of the workspace in front.
    pub(super) fn open_plugin_screen(&mut self, view: View, id: &str) {
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.workspace_in_front() else { return self.opening_failed(view, "Open a project first.") };
        let Some(plugin) = bar.projects.plugins.iter().flatten().find(|plugin| plugin.id == id && plugin.on) else { return self.opening_failed(view, "This plugin is gone or off.") };
        let by = self.plugin_screen.side.as_ref().filter(|side| side.key() == (id, ws.root.as_str())).map_or_else(|| default_by(bar), |side| side.by.clone());
        let Some(mut page) = PluginScreen::new(plugin, ws.id.clone(), ws.root.clone(), by, false) else { return };
        page.card = self.plugin_screen.side.as_ref().map(|side| side.card.clone()).unwrap_or_default();
        let side = self.plugin_screen.side.take();
        self.close_middle(view);
        self.agent_picker = None;
        self.finding = None;
        self.screen = None;
        self.plugin_screen = ScreenCard { page: Some(page), side, ..ScreenCard::default() };
        self.pressed = None;
        self.forget_pointer(view);
        self.ask_plugin_run(view);
        view.request_frame();
    }

    pub(super) fn close_plugin_screen(&mut self, view: View) {
        self.plugin_screen.page = None;
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// Whether the panel shows the Plugins' side.
    fn plugins_panel(&self) -> Option<Rect> {
        self.bar.as_ref().filter(|bar| bar.panel == sidebar::Panel::Plugins).and_then(Bar::panel_area)
    }

    /// The screen in the panel, of the first Plugin on that has one, for the
    /// project in front: made anew once either changed; its card is what
    /// the Plugin's panel keeps.
    fn tend_plugin_side(&mut self) {
        if self.plugins_panel().is_none() {
            return;
        }
        let Some(bar) = &self.bar else { return };
        let Some(ws) = bar.workspace_in_front() else {
            self.plugin_screen.side = None;
            return;
        };
        let Some(plugin) = bar.projects.plugins.iter().flatten().find(|plugin| plugin.on && plugin.screen.is_some()) else {
            self.plugin_screen.side = None;
            return;
        };
        if self.plugin_screen.side.as_ref().is_none_or(|side| side.key() != (plugin.id.as_str(), ws.root.as_str())) {
            self.plugin_screen.side = PluginScreen::new(plugin, ws.id.clone(), ws.root.clone(), default_by(bar), true);
            self.plugin_screen.asked = None;
        }
        let card = plugin.panel.as_ref().and_then(|(name, _)| self.plugin_panels.shown.iter().find(|(shown, _)| shown == name)).map(|(_, rows)| rows.clone()).unwrap_or_default();
        for screen in self.plugin_screen.both() {
            if screen.key() == (plugin.id.as_str(), ws.root.as_str()) {
                screen.card.clone_from(&card);
            }
        }
    }

    /// The screen whose run is asked for: the whole one, else the panel's
    /// while it shows.
    fn read_screen(&self) -> Option<&PluginScreen> {
        self.plugin_screen.page.as_ref().or_else(|| self.plugin_screen.side.as_ref().filter(|_| self.plugins_panel().is_some()))
    }

    /// Asks the computer for the run anew, where nothing is asked yet.
    fn ask_plugin_run(&mut self, view: View) {
        let Some(page) = self.read_screen() else { return };
        if self.plugin_screen.asking.is_some() {
            return;
        }
        let key: Key = (page.plugin.clone(), page.root.clone());
        let stamp = page.stamp.clone();
        let (route, waker, (tx, rx)) = (self.connection.clone(), view.waker(), mpsc::channel());
        let spawned = std::thread::Builder::new().name("plugin-run".into()).spawn(move || {
            let answer = crate::app::projects::request(&route, &["plugin-run", &key.0, &key.1, &stamp]).unwrap_or_else(|_| "same".into());
            if tx.send((key, answer)).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.plugin_screen.asking = Some(rx);
            self.plugin_screen.asked = Some(Instant::now());
        }
    }

    /// Takes in the run as it was told, and asks again once it is time.
    fn tend_plugin_screen(&mut self, view: View) {
        if let Some(told) = self.plugin_screen.paging.as_ref().and_then(|told| told.try_recv().ok()) {
            self.plugin_screen.paging = None;
            match told {
                Ok(url) => self.open_link_in(view, None, &url, super::previews::Open::Moonship),
                Err(why) => self.say_on_plugin_screen(why),
            }
            view.request_frame();
        }
        self.tend_plugin_side();
        if let Some(answer) = &self.plugin_screen.asking {
            match answer.try_recv() {
                Ok((key, answer)) => {
                    self.plugin_screen.asking = None;
                    let mut news = false;
                    for screen in self.plugin_screen.both() {
                        if screen.key() == (key.0.as_str(), key.1.as_str()) {
                            news |= screen.take(&answer);
                        }
                    }
                    if news {
                        view.request_frame();
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.plugin_screen.asking = None,
            }
        }
        let Some(page) = self.read_screen() else { return };
        let every = if page.works() { WORKING } else { RESTING };
        match self.plugin_screen.asked {
            Some(at) if at.elapsed() < every => {
                let due = at + every;
                if self.plugin_screen.due.is_none_or(|was| was <= Instant::now() || was > due) {
                    self.plugin_screen.due = Some(due);
                    view.waker().wake_after(due - Instant::now());
                }
            }
            _ => self.ask_plugin_run(view),
        }
    }

    pub(super) fn plugin_screen_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Frame | Event::Wake) {
            self.tend_plugin_screen(view);
            return false;
        }
        if self.plugin_screen.page.is_none() {
            return false;
        }
        match event {
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::CloseTerminal | Command::NavigateBack) => {
                    self.close_plugin_screen(view);
                    return true;
                }
                Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::ToggleSidebar | Command::ToggleInspector) | None => return false,
                Some(_) => {
                    self.close_plugin_screen(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Scroll(_) | Event::Left => {}
            // Nothing on it takes words: they do not go to what is behind it.
            Event::Text(_) | Event::Paste(_) | Event::Marked { .. } => return true,
            _ => return false,
        }
        let (mine, room) = (self.for_middle(event), self.middle_room());
        if !mine {
            return false;
        }
        let scale = self.glyphs.scale;
        let Some(page) = &mut self.plugin_screen.page else { return false };
        let outcome = page.input(view, event, room, scale);
        self.plugin_screen_did(view, outcome, false);
        view.request_frame();
        true
    }

    /// What the pointer does over the screen in the panel.
    pub(super) fn plugin_side_input(&mut self, view: View, event: &Event) -> bool {
        let Some(panel) = self.plugins_panel() else { return false };
        if self.plugin_screen.side.is_none() || self.card_in_front() {
            return false;
        }
        let inside = match event {
            Event::Mouse(m) => panel.contains(m.x, m.y) && !self.bar.as_ref().is_some_and(|bar| bar.panel_grip(m.x, m.y)),
            Event::Scroll(s) => panel.contains(s.x, s.y),
            Event::Left => true,
            _ => false,
        };
        if !inside {
            if matches!(event, Event::Mouse(_)) {
                let scale = self.glyphs.scale;
                if let Some(side) = &mut self.plugin_screen.side {
                    side.input(view, &Event::Left, panel, scale);
                }
            }
            return false;
        }
        let scale = self.glyphs.scale;
        let Some(side) = &mut self.plugin_screen.side else { return false };
        let outcome = side.input(view, event, panel, scale);
        self.plugin_screen_did(view, outcome, true);
        view.request_frame();
        !matches!(event, Event::Left)
    }

    fn plugin_screen_did(&mut self, view: View, outcome: Outcome, side: bool) {
        let Some(page) = (if side { &self.plugin_screen.side } else { &self.plugin_screen.page }) else { return };
        let (id, workspace) = (page.plugin.clone(), page.workspace.clone());
        let agent = match &page.by {
            By::Agent(agent) if !agent.is_empty() => Some(agent.clone()),
            _ => None,
        };
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_plugin_screen(view),
            Outcome::Whole => self.open_plugin_screen(view, &id),
            Outcome::Sweep(By::Script) => {
                let Some(script) = page.script.clone() else { return };
                self.run_plugin_word(view, &workspace, "Sweep", crate::plugins::word(&id, &script, None, &[]));
            }
            Outcome::Sweep(By::Agent(_)) => {
                let Some(sweep) = page.sweep.clone() else { return };
                self.run_plugin_word(view, &workspace, "Sweep", crate::plugins::word(&id, &sweep, agent.as_deref(), &[]));
            }
            Outcome::With(under) => {
                let mut menu = Menu::new();
                if page.script.is_some() {
                    menu.choose("Script, without an agent", page.by == By::Script, Offer::PluginScreenBy(By::Script));
                }
                if page.sweep.is_some() {
                    for agent in self.bar.as_ref().map(|bar| bar.projects.agents.clone()).unwrap_or_default() {
                        let chosen = page.by == By::Agent(agent.clone());
                        menu.choose(agent.clone(), chosen, Offer::PluginScreenBy(By::Agent(agent)));
                    }
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::Act(action) => self.take_plugin_action(view, &id, &workspace, agent, action),
        }
    }

    /// Who sweeps, as the menu beside Sweep chose: for the panel's and the
    /// whole screen alike.
    pub(super) fn plugin_screen_by(&mut self, view: View, by: By) {
        for screen in self.plugin_screen.both() {
            screen.by = by.clone();
        }
        view.request_frame();
    }

    /// What a finding's button does.
    fn take_plugin_action(&mut self, view: View, id: &str, workspace: &str, agent: Option<String>, action: Action) {
        match action.does {
            Does::Run { command, input } => {
                let input: Vec<&str> = if input.is_empty() { vec![] } else { vec![&input] };
                self.run_plugin_word(view, workspace, &action.label, crate::plugins::word(id, &command, agent.as_deref(), &input));
            }
            Does::Ask { skill, text } => {
                let command = format!("{}{skill}", crate::plugins::ASK);
                self.run_plugin_word(view, workspace, &action.label, crate::plugins::word(id, &command, agent.as_deref(), &[&text]));
            }
            Does::Copy(text) => {
                let said = if view.set_pasteboard_text(&text).is_ok() { "Copied." } else { "Could not copy." };
                self.say_on_plugin_screen(said.into());
            }
            Does::Open { path, line } => self.open_file_of(view, workspace, 0, path, line as usize),
            Does::Link(url) => self.open_link_in(view, None, &url, super::previews::Open::Moonship),
            Does::Page(path) => self.open_plugin_page(view, id, &path),
        }
    }

    pub(super) fn say_on_plugin_screen(&mut self, words: String) {
        for screen in self.plugin_screen.both() {
            screen.say(words.clone());
        }
    }

    /// Opens a Tab of the workspace that runs `argv`, a Plugin's word: an
    /// agent as a Chat where it has one, in front, as the screen in the
    /// middle steps aside for it and the panel goes on telling the run.
    fn run_plugin_word(&mut self, view: View, workspace: &str, label: &str, argv: Vec<String>) {
        let Some(ws) = self.bar.as_ref().and_then(|bar| bar.projects.saved().find(|ws| ws.id == workspace).cloned()) else { return self.say_on_plugin_screen("Its workspace is gone.".into()) };
        let (_, _, env) = self.connection.shell(&self.settings);
        let request = Request::WorkspaceProgram { workspace: ws.id.clone(), argv: crate::plugins::in_chat(argv), cwd: ws.folder.clone(), env };
        self.close_plugin_screen(view);
        self.set_aside();
        let answer = self.begin_opening(view, label.to_owned(), false);
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.say_on_plugin_screen("Could not open a Tab.".into());
        }
        self.plugin_screen.asked = None;
    }

    /// An HTML page of the Plugin, or of the project's reports, which the
    /// computer of the folder serves and its browser opens.
    fn open_plugin_page(&mut self, view: View, id: &str, path: &str) {
        let Some(root) = self.plugin_screen.page.as_ref().or(self.plugin_screen.side.as_ref()).map(|page| page.root.clone()) else { return };
        let words = [id.to_owned(), root, path.to_owned()];
        let (route, waker, (tx, rx)) = (self.connection.clone(), view.waker(), mpsc::channel());
        let spawned = std::thread::Builder::new().name("plugin-page".into()).spawn(move || {
            let told = crate::app::projects::request(&route, &["plugin-page", &words[0], &words[1], &words[2]]).map(|url| url.trim().to_owned());
            if tx.send(told).is_ok() {
                waker.wake();
            }
        });
        if spawned.is_ok() {
            self.plugin_screen.paging = Some(rx);
        }
    }

    pub(super) fn draw_plugin_screen(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.plugin_screen.page {
            page.step.set(self.turned_step());
            if page.works() {
                self.wake_for_signs(view, Duration::from_millis(500));
            }
            page.draw(self.middle_room(), self.glyphs.scale, &self.theme, over);
        }
    }

    /// The screen in the panel, where it is: whether it drew.
    pub(super) fn draw_plugin_side(&self, view: View, panel: Rect, marks: &mut Vec<Mark<'_>>) -> bool {
        let Some(side) = &self.plugin_screen.side else { return false };
        side.step.set(self.turned_step());
        if side.works() {
            self.wake_for_signs(view, Duration::from_millis(500));
        }
        side.draw(panel, self.glyphs.scale, &self.theme, marks);
        true
    }

    pub(super) fn describe_plugin_screen(&self) -> String {
        let mut out = self.plugin_screen.page.as_ref().map(|page| page.describe(self.middle_room(), self.glyphs.scale)).unwrap_or_default();
        if let (Some(side), Some(panel)) = (&self.plugin_screen.side, self.plugins_panel()) {
            out += &side.describe(panel, self.glyphs.scale);
        }
        out
    }
}

/// Who sweeps first: the first agent of the computer, else the script.
fn default_by(bar: &Bar) -> By {
    bar.projects.agents.first().map_or(By::Script, |agent| By::Agent(agent.clone()))
}
