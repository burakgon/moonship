//! The Agents card in the window: the computers it shows, and where what is
//! chosen on it goes.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::agents::{Agents, Change, Outcome, Section};

impl Viewer {
    /// Opens the card, a section for each computer that answers: this one
    /// first. Asked again, it goes.
    pub(super) fn open_agents_card(&mut self, view: View) {
        view.request_frame();
        if self.agents_card.take().is_some() {
            return;
        }
        let mut sections = Vec::new();
        if let Some(bar) = &self.bar {
            sections.push(section(&self.connection, bar));
        }
        let routes = self.fleet.routes();
        for (name, bar) in self.fleet.ready_bars() {
            if name == self.connection.name() {
                continue;
            }
            if let Some(route) = routes.iter().find(|route| route.name() == name) {
                sections.push(section(route, bar));
            }
        }
        sections.sort_by_key(|section| section.computer != "local");
        self.new_tab_card = None;
        self.finding = None;
        self.screen = None;
        self.agents_card = Some(Agents::open(sections, &view.waker()));
        self.pressed = None;
        self.forget_pointer(view);
    }

    pub(super) fn close_agents_card(&mut self, view: View) {
        self.agents_card = None;
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    pub(super) fn agents_input(&mut self, view: View, event: &Event) -> bool {
        if matches!(event, Event::Frame) {
            self.tend_updates(view);
            return false;
        }
        let Some(card) = &mut self.agents_card else { return false };
        match event {
            Event::Wake => {
                // Versions and plans come with a wake too: drawn as they do.
                card.poll(&view.waker());
                card.look(&view.waker());
                view.request_frame();
                if let Some((section, ids)) = card.pressed() {
                    self.update_agents(view, section, ids);
                }
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    card.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::CloseTerminal) => {
                    self.close_agents_card(view);
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) => {
                    self.close_agents_card(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        match card.input(view, event, self.size, self.glyphs.scale) {
            Outcome::Stay => {}
            Outcome::Close => self.close_agents_card(view),
            Outcome::Refresh => card.ask(&view.waker(), true),
            Outcome::More(section, id, under) => {
                let Some(profile) = card.profile(section, &id) else { return true };
                let mut menu = Menu::new();
                for change in Change::of(profile) {
                    if change == Change::Remove || change == Change::SignIn {
                        menu.rule();
                    }
                    menu.add(change.label(), Offer::AgentChange(section, id.clone(), change));
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::Agents(under) => {
                let chosen = card.form.as_ref().map(|form| form.agent);
                let mut menu = Menu::new();
                for agent in card.installed() {
                    menu.choose(agent.title(), Some(agent) == chosen, Offer::AgentPick(agent));
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::SignIn(section, profile) => self.sign_in(view, section, profile),
            Outcome::Open(path) => self.open_profiles_file(view, path),
        }
        true
    }

    /// Tells each section of the card which Terminals named for an update
    /// run on its computer, as its list has them now; and asks its versions
    /// anew where one of them ended, so that the card shows what it brought.
    fn tend_updates(&mut self, view: View) {
        let Some(card) = &mut self.agents_card else { return };
        let mut ended = Vec::new();
        for (at, section) in card.sections.iter_mut().enumerate() {
            let bar = match section.computer == self.connection.name() {
                true => self.bar.as_ref(),
                false => self.fleet.ready_bars().find(|(name, _)| *name == section.computer).map(|(_, bar)| bar),
            };
            let Some(now) = bar.map(updates_in) else { continue };
            if section.updating.iter().any(|name| !now.contains(name)) {
                ended.push(at);
            }
            section.updating = now;
        }
        for at in ended {
            card.ask_versions(at, &view.waker());
            view.request_frame();
        }
        card.look(&view.waker());
    }

    /// Updates the agents of `ids` of a section in a Terminal on its
    /// computer, as their versions were just read: where agents of theirs
    /// are at work there, once the person says so.
    fn update_agents(&mut self, view: View, section: usize, ids: Vec<String>) {
        let Some(section) = self.agents_card.as_ref().and_then(|card| card.sections.get(section)) else { return };
        // One that is no longer behind, as read just now, is left out.
        let ids: Vec<String> = ids.into_iter().filter(|id| section.connection.version(id).is_none_or(|told| told.updatable())).collect();
        let profiles: Vec<&crate::app::new_tab::Profile> = ids.iter().filter_map(|id| section.profiles.iter().flatten().find(|profile| profile.id == *id)).collect();
        if profiles.is_empty() {
            view.request_frame();
            return;
        }
        let label = format!("Update {}", crate::versions::and(&profiles.iter().map(|profile| profile.title.clone()).collect::<Vec<_>>()));
        let place = section.place();
        // As many as each reading told, by agent: what they work on is not
        // claimed.
        let mut lines = Vec::new();
        for profile in &profiles {
            let agent = profile.agent.title();
            let line = match section.connection.version(&profile.id).map_or(0, |told| told.busy) {
                0 => continue,
                1 => format!("1 {agent} agent is at work on {place}."),
                n => format!("{n} {agent} agents are at work on {place}."),
            };
            if !lines.contains(&line) {
                lines.push(line);
            }
        }
        let computer = section.computer.clone();
        if lines.is_empty() {
            self.update_now(view, computer, ids, label);
            return;
        }
        use crate::app::question::{Question, Tone, Words};
        let words = Words { card: "update card", cancel: "cancel", accept: "confirm" };
        let question = Question::new(words, format!("{label} now?"), lines.into_iter().map(|line| (Tone::Busy, line)).collect(), "Update");
        self.ask(view, super::confirm::Matter::Update { computer, ids, label }, question);
    }

    /// Opens on `computer` the Terminal that updates the agents of `ids`,
    /// as Open to Sign In opens one: the card goes, the window goes to
    /// that computer, and the Terminal opens in front, where the Terminal
    /// in front works there.
    pub(super) fn update_now(&mut self, view: View, computer: String, ids: Vec<String>, label: String) {
        self.close_agents_card(view);
        if computer != self.connection.name() && !self.go_to(view, &computer) {
            return;
        }
        self.set_aside();
        let Some(bar) = &self.bar else { return };
        let workspace = bar.focus().and_then(|id| bar.projects.workspace(id)).filter(|_| bar.projects.ready).cloned();
        let (_, start, env) = self.connection.shell(&self.settings);
        let argv = vec![format!("{}{}", crate::versions::UPDATE, ids.join(","))];
        let Some(request) = self.agent_request(workspace, argv, start, env) else { return };
        let answer = self.begin_opening(view, label, false);
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
        }
    }

    /// What a ⋯ of the card offered.
    pub(super) fn agent_change(&mut self, view: View, section: usize, id: String, change: Change) {
        let Some(card) = &mut self.agents_card else { return };
        if change == Change::SignIn {
            if let Some(profile) = card.profile(section, &id).cloned() {
                self.sign_in(view, section, profile);
            }
            return;
        }
        card.begin(section, &id, change);
        view.request_frame();
    }

    pub(super) fn agent_pick(&mut self, view: View, agent: agents::Agent) {
        if let Some(card) = &mut self.agents_card {
            card.choose_agent(agent);
            view.request_frame();
        }
    }

    /// Starts the profile in a Terminal on its own computer, where it signs
    /// in as it does by itself, and puts the card away.
    fn sign_in(&mut self, view: View, section: usize, profile: crate::app::new_tab::Profile) {
        let Some(computer) = self.agents_card.as_ref().and_then(|card| card.sections.get(section)).map(|section| section.computer.clone()) else { return };
        self.close_agents_card(view);
        if computer != self.connection.name() && !self.go_to(view, &computer) {
            return;
        }
        self.set_aside();
        self.open_profile_in(view, None, &profile, false, (&profile.model, &profile.effort));
    }

    /// Opens this computer's file of profiles in the editor the system has
    /// for text, making it first as its Core would.
    fn open_profiles_file(&mut self, view: View, path: String) {
        let path = PathBuf::from(path);
        if !path.exists() {
            if let Some(folder) = path.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            if let Err(why) = crate::hooks::write(&path, Some(crate::profiles::HEADER.to_owned()), true) {
                if let Some(form) = self.agents_card.as_mut().and_then(|card| card.form.as_mut()) {
                    form.problem = Some(why);
                }
                return;
            }
        }
        if self.control {
            self.opened = Some(path);
            return;
        }
        #[cfg(target_os = "macos")]
        let mut editor = std::process::Command::new("/usr/bin/open");
        #[cfg(target_os = "macos")]
        editor.arg("-t");
        #[cfg(target_os = "linux")]
        let mut editor = std::process::Command::new("xdg-open");
        if let Ok(mut open) = editor.arg(&path).spawn() {
            drop(std::thread::spawn(move || open.wait()));
        }
        view.request_frame();
    }

    pub(super) fn draw_agents_card(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(card) = &self.agents_card {
            let at = card.draw(self.size, self.glyphs.scale, &self.theme, over);
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_agents_card(&self) -> String {
        self.agents_card.as_ref().map(|card| card.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}

/// The part of the Agents card of the computer of `connection`, whose list
/// is `bar`.
pub(super) fn section(connection: &Connection, bar: &Bar) -> Section {
    // As the list calls it.
    let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
    let title = if connection.name() == "local" { here.to_owned() } else { connection.name().to_owned() };
    let profiles = bar.projects.profiles.clone().filter(|_| bar.projects.ready);
    let mut section = Section::new(connection.name().to_owned(), title, connection.clone(), profiles);
    section.versions = bar.projects.ready && bar.projects.versions;
    section.updating = updates_in(bar);
    section
}

/// What the Terminals that update agents on a computer are called after
/// "Update ", as its list has them: those that run Moonship's own program
/// and no agent, as the Core opens them for an update, until its updates
/// ended and it only waits for Return. A Terminal of the person's that
/// they named so updates nothing.
fn updates_in(bar: &Bar) -> Vec<String> {
    bar.ids()
        .into_iter()
        .filter_map(|id| bar.terminal_facts(id))
        .filter(|facts| facts.exited.is_none() && facts.program == "moonship" && facts.app.is_empty() && facts.title != crate::versions::ENDED)
        .filter_map(|facts| facts.name.strip_prefix("Update ").map(str::to_owned))
        .collect()
}
