//! The agent picker in the window: what it is told of the computer it
//! chooses on, and where what is chosen or opened on it goes. How each use
//! opens it is written at the head of `app/agent_picker.rs`.
use super::*;
use crate::app::agent_picker::{AgentPicker, Chosen, Offers, Outcome, Start, Use};

impl Viewer {
    /// Opens the picker in *choose*, as the composer of new work does:
    /// under `under`, flush with its left edge, on what is chosen now, for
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

    /// Opens the picker of "+" under it, on the computer in front and the
    /// account started last from this window; or puts it away where it
    /// shows already.
    pub(super) fn open_agent_picker(&mut self, view: View) {
        view.request_frame();
        if self.agent_picker.take().is_some_and(|picker| matches!(picker.use_, Use::Open { .. })) {
            return;
        }
        let Some(bar) = &self.bar else { return };
        // Where "+" is, else where it would be.
        let under = bar.place_of(Button::Add).unwrap_or(Rect { x: self.size.0 as i32 / 3, y: (60. * self.glyphs.scale) as i32, width: 0, height: 0 });
        let connection = self.connection.clone();
        let offers = self.offers_of(&connection);
        let last = self.started_last.get(connection.name()).cloned();
        self.finding = None;
        self.agent_picker = Some(AgentPicker::open(view, connection, offers, under, last.as_deref(), self.settings.chat));
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// What can be chosen on a computer, as its list tells it.
    fn offers_of(&self, connection: &Connection) -> Offers {
        let bar = if self.connection.same(connection) { self.bar.as_ref() } else { self.fleet.bar(connection) };
        let Some(projects) = bar.map(|bar| &bar.projects) else { return Offers { profiles: Some(vec![]), ..Offers::default() } };
        let agents: Vec<agents::Agent> = agents::OFFERED.into_iter().filter(|agent| connection.available(*agent)).collect();
        Offers {
            profiles: projects.profiles.clone().filter(|_| projects.ready),
            resume: !agents.is_empty() && projects.conversations,
            agents,
            chats: projects.chat_agents.clone(),
            browser: self.has_browser(),
        }
    }

    pub(super) fn close_agent_picker(&mut self, view: View) {
        self.agent_picker = None;
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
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
    }

    pub(super) fn agent_picker_input(&mut self, view: View, event: &Event) -> bool {
        let Some(picker) = &mut self.agent_picker else { return false };
        // What "+" offers is of the computer in front.
        if matches!(picker.use_, Use::Open { .. }) && !picker.connection.same(&self.connection) {
            self.close_agent_picker(view);
            return false;
        }
        match event {
            Event::Wake => {
                picker.poll(view);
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
                Some(Command::NewTabCard) if matches!(picker.use_, Use::Open { .. }) => {
                    self.close_agent_picker(view);
                    return true;
                }
                // A history is never emptied out of sight.
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) => {
                    self.close_agent_picker(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        match picker.input(view, event, self.size, self.glyphs.scale) {
            Outcome::Stay => {}
            Outcome::Close => self.close_agent_picker(view),
            Outcome::Chosen(chosen) => self.agent_chosen(view, &chosen),
            Outcome::Open(start) => self.start_from_picker(view, start),
            Outcome::Agent(agent) => {
                self.close_agent_picker(view);
                self.set_aside();
                self.open_agent(view, agent);
            }
            Outcome::Command(command) => {
                self.close_agent_picker(view);
                self.handle(view, Event::Command(command as isize));
            }
            Outcome::OpenAs(chat) => self.set_open_as(view, chat),
            Outcome::Agents => {
                self.close_agent_picker(view);
                self.open_agents_card(view);
            }
        }
        true
    }

    /// Starts a profile on the computer in front, in the workspace in
    /// front, as an agent in a new tab is started: the picker goes, and
    /// what the computer refuses is said where the tab was to be.
    fn start_from_picker(&mut self, view: View, start: Start) {
        let Some(bar) = &self.bar else { return };
        let workspace = bar.focus().and_then(|id| bar.projects.workspace(id)).filter(|_| bar.projects.ready).cloned();
        let (_, folder, env) = self.connection.shell(&self.settings);
        let Some(request) = self.agent_request(workspace, start.argv, folder, env) else { return };
        self.close_agent_picker(view);
        self.set_aside();
        let answer = self.begin_opening_profile(view, start.title, start.profile);
        self.opening_chat(super::projects::starts_chat(&request));
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
        }
    }

    pub(super) fn draw_agent_picker(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(picker) = &self.agent_picker
            && let Some(at) = picker.draw(self.size, self.glyphs.scale, &self.theme, over)
        {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_agent_picker(&self) -> String {
        self.agent_picker.as_ref().map(|picker| picker.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}
