//! The agent picker in the window: what it is told of the computer it
//! chooses on, and where what is chosen or opened on it goes. How each use
//! opens it is written at the head of `app/agent_picker.rs`.
use super::*;
use crate::app::agent_picker::{AgentPicker, Chosen, Held, NUMBERED, Offers, Outcome, Start, Use};

impl Viewer {
    /// Opens the picker in *choose*, as the composer of new work does:
    /// under the composer `under`, as wide, on what is chosen now, for
    /// the computer `connection` is. Each change comes back through
    /// `agent_chosen`; Return, Esc or a press outside closes it.
    pub(super) fn choose_agent(&mut self, view: View, connection: &Connection, under: Rect, chosen: &Chosen) {
        view.request_frame();
        let offers = self.offers_of(connection);
        self.finding = None;
        self.agent_picker = Some(AgentPicker::choose(view, connection.clone(), offers, under, chosen));
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// Opens the picker in *choose* for the fallback of the profile `of`
    /// on `connection`, under the control of its form, on the one it has
    /// now: what Return or a press takes goes to the Agents page.
    pub(super) fn pick_fallback(&mut self, view: View, connection: &Connection, under: Rect, of: &str, now: &str) {
        view.request_frame();
        let offers = self.offers_of(connection);
        self.finding = None;
        self.agent_picker = Some(AgentPicker::choose_fallback(view, connection.clone(), offers, under, of, now));
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// What the picker of a fallback took: the Agents page sets it, and the
    /// picker goes.
    fn fallback_chosen(&mut self, view: View, chosen: &Chosen) {
        let of = self.agent_picker.as_ref().and_then(AgentPicker::fallback_of).map(str::to_owned);
        self.close_agent_picker(view);
        if let (Some(of), Some(card)) = (of, &mut self.agents_card) {
            let tab = card.tab;
            card.change(tab, &of, crate::app::agents::Change::Fallback(chosen.profile.clone().unwrap_or_default()), &view.waker());
        }
    }

    /// Opens the picker of "+" under it, on the computer in front and the
    /// profile new work in the project in front opens on. Or puts it away
    /// where it shows already.
    pub(super) fn open_agent_picker(&mut self, view: View) {
        view.request_frame();
        self.picker_closed();
        if self.agent_picker.take().is_some_and(|picker| matches!(picker.use_, Use::Open { .. })) {
            return;
        }
        let Some(bar) = &self.bar else { return };
        // Where "+" is, else where it would be.
        let under = bar.place_of(Button::Add).unwrap_or(Rect { x: self.size.0 as i32 / 3, y: (60. * self.glyphs.scale) as i32, width: 0, height: 0 });
        let connection = self.connection.clone();
        let offers = self.offers_of(&connection);
        let on = bar.projects.opens_on(bar.workspace_in_front());
        self.finding = None;
        self.agent_picker = Some(AgentPicker::open(view, connection, offers, under, on.as_deref(), self.settings.chat));
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// Opens the picker of work without a project, on the computer in front:
    /// what stands in its home folder can be a Terminal or an agent, as a new
    /// tab can. Only the main window has such work.
    pub(super) fn open_loose_picker(&mut self, view: View) {
        if !self.main() {
            return self.have_main(view, true, |main, view| main.open_loose_picker(view));
        }
        view.request_frame();
        self.picker_closed();
        let connection = self.connection.clone();
        let offers = self.offers_of(&connection);
        let Some(bar) = &self.bar else { return };
        // On the profile of all projects: it is in none.
        let (on, area) = (bar.projects.usual_in(""), bar.main_area());
        self.finding = None;
        let picker = AgentPicker::open(view, connection, offers, Rect::default(), on.as_deref(), self.settings.chat).without_project();
        picker.keep_within(area);
        self.agent_picker = Some(picker);
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// Opens the picker in *fixed* above the model chip `chip` of the chat
    /// of `id` in front, with the models and efforts it offers; nothing
    /// where it lets neither be changed.
    pub(super) fn hold_agent_picker(&mut self, view: View, id: u32, chip: Rect) {
        view.request_frame();
        // What a start of Codex offers stands in where its chat told no
        // models: asked now, it comes while the picker shows.
        if self.held_agent(id) == Some(agents::Agent::Codex) {
            self.connection.ask_models(&[agents::Agent::Codex.name().to_owned()], &view.waker());
        }
        let Some(held) = self.held_of(id) else { return };
        self.finding = None;
        self.agent_picker = Some(AgentPicker::hold(view, self.connection.clone(), chip, held));
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// The chat of `id` on the computer in front as *fixed* shows it: its
    /// options as it tells them, and the account its Terminal runs, where
    /// the window knows it.
    fn held_of(&self, id: u32) -> Option<Held> {
        let state = self.talks.options(&self.connection, id)?;
        let bar = self.bar.as_ref()?;
        let profile = bar.profile_of(id);
        let agent = self.held_agent(id);
        // What a start of it offers, none while that is still asked.
        let known = agent.and_then(|agent| self.connection.models(agent.name()));
        let asking = known.is_none() && agent.is_some_and(|agent| self.connection.asking_models(agent.name()));
        let start: Option<&[crate::models::Model]> = match &known {
            Some(models) => Some(models),
            None if asking => None,
            None => Some(&[]),
        };
        let account = profile.map(|profile| crate::app::text_field::visible(profile.whose(&self.connection.who(profile)))).unwrap_or_default();
        Held::of(id, &state, agent, account, profile.map(|profile| profile.id.clone()), start)
    }

    /// The agent of the chat of `id`, where the window knows it.
    fn held_agent(&self, id: u32) -> Option<agents::Agent> {
        let bar = self.bar.as_ref()?;
        bar.profile_of(id).map(|profile| profile.agent).or_else(|| bar.agent_in(id))
    }

    /// Reads the chat *fixed* shows anew: whether it is still the chat in
    /// front, on the same computer, offering something. Once it is not, it
    /// is gone for good. It keeps to the main area as it is now.
    fn hold_still(&self) -> bool {
        let Some(picker) = &self.agent_picker else { return false };
        if let Some(bar) = &self.bar {
            picker.keep_within(bar.main_area());
        }
        let Some(id) = picker.held_terminal() else { return true };
        let front = picker.connection.same(&self.connection) && self.bar.as_ref().and_then(Bar::selection) == Some(id);
        match self.held_of(id).filter(|_| front && !picker.gone()) {
            Some(held) => {
                picker.held_now(held);
                true
            }
            None => {
                picker.go();
                false
            }
        }
    }

    /// What can be chosen on a computer, as its list tells it.
    pub(super) fn offers_of(&self, connection: &Connection) -> Offers {
        let bar = if self.connection.same(connection) { self.bar.as_ref() } else { self.fleet.bar(connection) };
        let Some(projects) = bar.map(|bar| &bar.projects) else { return Offers { profiles: Some(vec![]), ..Offers::default() } };
        let agents: Vec<agents::Agent> = agents::OFFERED.into_iter().filter(|agent| connection.available(*agent)).collect();
        Offers {
            profiles: projects.profiles.clone().filter(|_| projects.ready),
            works: Some(projects.task_agents.clone()),
            resume: !agents.is_empty() && projects.conversations,
            agents,
            chats: projects.chat_agents.clone(),
            browser: self.has_browser_of(connection),
            defaults: projects.last_start.as_ref().is_some_and(|last| last.usual.is_some()),
        }
    }

    pub(super) fn close_agent_picker(&mut self, view: View) {
        self.agent_picker = None;
        if let Some(card) = &mut self.starting.card {
            card.unpick();
        }
        self.picker_closed();
        view.tool_tip(None);
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// The picker, which asks its computer as it opens, was told of other
    /// profiles than the list has, as of an agent installed since: the list
    /// is read again, and the picker and the page under it follow that.
    fn list_agents_anew(&mut self) {
        let Some(picker) = &self.agent_picker else { return };
        let Some(told) = picker.profiles().map(<[_]>::to_vec) else { return };
        let connection = picker.connection.clone();
        if let Some(bar) = self.bar_of(&connection)
            && bar.projects.ready
            && bar.projects.profiles.as_ref().is_some_and(|listed| *listed != told)
        {
            bar.projects.refresh();
        }
    }

    /// The list of a computer came, or changed, while the picker shows: it
    /// offers what that computer tells now.
    pub(super) fn agent_picker_listed(&mut self, view: View) {
        let Some(connection) = self.agent_picker.as_ref().map(|picker| picker.connection.clone()) else { return };
        let offers = self.offers_of(&connection);
        if let Some(picker) = &mut self.agent_picker {
            picker.listed(view, offers);
            view.request_frame();
        }
        // Another place or project may be all it takes for one more agent.
        self.tell_adds();
    }

    /// The picker the "+" opened hangs from it, wherever the strip has it
    /// since.
    pub(super) fn follow_plus(&mut self) {
        let plus = self.bar.as_ref().and_then(|bar| bar.place_of(Button::Add));
        if let Some(picker) = &mut self.agent_picker {
            picker.follow(plus);
        }
    }

    pub(super) fn agent_picker_input(&mut self, view: View, event: &Event) -> bool {
        self.follow_plus();
        // The chat of *fixed* goes with another chat or computer in front.
        if self.agent_picker.is_some() && !self.hold_still() {
            self.close_agent_picker(view);
            return false;
        }
        let Some(picker) = &mut self.agent_picker else { return false };
        // What "+" offers is of the computer in front.
        if matches!(picker.use_, Use::Open { .. }) && !picker.connection.same(&self.connection) {
            self.close_agent_picker(view);
            return false;
        }
        match event {
            Event::Wake => {
                if picker.poll(view) {
                    self.list_agents_anew();
                }
                view.request_frame();
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    picker.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::CloseTerminal) => {
                    self.close_agent_picker(view);
                    return true;
                }
                // New Tab… puts away the picker it opened.
                Some(Command::NewTabCard) if matches!(picker.use_, Use::Open { .. }) && !picker.loose() => {
                    self.close_agent_picker(view);
                    return true;
                }
                // The keys that open it for work without a project, pressed
                // again, open a Terminal there, as its row says.
                Some(Command::NewHomeTerminal) if picker.loose() => {
                    self.of_agent_picker(view, Outcome::Loose(None));
                    return true;
                }
                // A history is never emptied out of sight.
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                // The keys of the Terminals are the models' while they show.
                Some(command) if let Some(row) = NUMBERED.iter().position(|other| *other == command)
                    && picker.models_show() =>
                {
                    let outcome = picker.number(row).unwrap_or(Outcome::Stay);
                    self.of_agent_picker(view, outcome);
                    view.request_frame();
                    return true;
                }
                Some(_) => {
                    self.close_agent_picker(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        let outcome = picker.input(view, event, self.size, self.glyphs.scale);
        // What the line of what a profile starts with says short, its tip
        // says whole.
        if let Event::Mouse(mouse) = event
            && mouse.kind == MouseKind::Moved
        {
            view.tool_tip(picker.tip(mouse.x, mouse.y, self.size, self.glyphs.scale).as_deref());
            self.pointer = picker.pointer(mouse.x, mouse.y, self.size, self.glyphs.scale);
        }
        self.of_agent_picker(view, outcome);
        true
    }

    /// Does what a press, or a key, in the picker asks for.
    fn of_agent_picker(&mut self, view: View, outcome: Outcome) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_agent_picker(view),
            Outcome::Chosen(chosen) if self.agent_picker.as_ref().is_some_and(|picker| picker.fallback_of().is_some()) => self.fallback_chosen(view, &chosen),
            Outcome::Chosen(chosen) if self.agent_picker.as_ref().is_some_and(|picker| picker.carried().is_some()) => self.carry_chosen(view, &chosen),
            Outcome::Chosen(chosen) => self.agent_chosen(view, &chosen),
            Outcome::Another(chosen) => self.page_adds(view, chosen.as_ref()),
            Outcome::Open(start) => self.start_from_picker(view, start),
            Outcome::Loose(start) => self.start_loose(view, start),
            Outcome::Agent(agent) => {
                let form = self.agent_picker.as_ref().and_then(AgentPicker::form_chosen);
                self.close_agent_picker(view);
                self.set_aside();
                self.open_agent_as(view, agent, form);
                self.keep_open_as(view, form);
            }
            Outcome::Command(command) => {
                self.close_agent_picker(view);
                self.handle(view, Event::Command(command as isize));
            }
            Outcome::Agents => self.agents_from_picker(view, super::agents_card::Door::Agents),
            Outcome::AddAccount => self.agents_from_picker(view, super::agents_card::Door::Add),
            Outcome::Arguments => self.agents_from_picker(view, super::agents_card::Door::Arguments),
            Outcome::Default { profile, model, effort } => self.set_default_choice(view, &profile, &model, &effort),
            Outcome::SetUp => {
                self.close_agent_picker(view);
                self.open_welcome(view, Some(crate::app::welcome::state::Step::Agents));
            }
            Outcome::Talk(option, value, last) => {
                if let Some(id) = self.agent_picker.as_ref().and_then(AgentPicker::held_terminal) {
                    self.talks.choose(&self.connection, id, &option, &value);
                }
                if last {
                    self.close_agent_picker(view);
                }
            }
        }
    }

    /// Starts a profile on the computer in front, in the workspace in
    /// front, as an agent in a new tab is started: the picker goes, and
    /// what the computer refuses is said where the tab was to be.
    pub(super) fn start_from_picker(&mut self, view: View, start: Start) {
        let start = self.continuation_falls_back(start);
        if self.start_continuation(view, &start) { return; }
        // A profile whose plan is used up starts its fallback, and says so.
        let start = self.fall_back(&self.connection.clone(), start);
        let Some(bar) = &self.bar else { return };
        let workspace = bar.tabs_go_to().cloned();
        let (_, folder, env) = self.connection.shell(&self.settings);
        let Some(request) = self.agent_request(workspace, start.argv, folder, env) else { return };
        let form = self.agent_picker.as_ref().and_then(AgentPicker::form_chosen);
        self.keep_open_as(view, form);
        self.close_agent_picker(view);
        self.page_gives_way(view);
        self.set_aside();
        let Some(answer) = self.press_opens(view, start.title, false) else { return };
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
        }
    }

    /// Starts what was chosen for work without a project in the home folder of
    /// the computer in front: a Terminal, or a profile as it would start in a
    /// tab, with the fallback of one whose plan is used up.
    fn start_loose(&mut self, view: View, start: Option<Start>) {
        let connection = self.connection.clone();
        let start = start.map(|start| self.fall_back(&connection, start));
        let form = self.agent_picker.as_ref().and_then(AgentPicker::form_chosen).filter(|_| start.is_some());
        self.keep_open_as(view, form);
        self.close_agent_picker(view);
        self.page_gives_way(view);
        self.set_aside();
        self.open_loose_as(view, "~".into(), start);
    }

    /// The "+" stays lit while the picker it opens stands under it.
    pub(super) fn agent_picker_lit(&self) -> Option<Button> {
        self.agent_picker.as_ref().filter(|picker| matches!(picker.use_, Use::Open { .. }) && !picker.loose()).map(|_| Button::Add)
    }

    pub(super) fn draw_agent_picker(&self, view: View, over: &mut Vec<Mark<'_>>) {
        // One the Agents page opened is drawn over it.
        if self.agents_card.is_none() {
            self.draw_agent_picker_now(view, over);
        }
    }

    /// The picker the Agents page opened, its fallback's, over the page.
    pub(super) fn draw_agent_picker_over_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if self.agents_card.is_some() {
            self.draw_agent_picker_now(view, over);
        }
    }

    fn draw_agent_picker_now(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if !self.hold_still() {
            return;
        }
        if let Some(picker) = &self.agent_picker
            && let Some(at) = picker.draw(self.size, self.glyphs.scale, &self.theme, over)
        {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_agent_picker(&self) -> String {
        if !self.hold_still() {
            return String::new();
        }
        self.agent_picker.as_ref().map(|picker| picker.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}
