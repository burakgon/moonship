//! The agent picker in the window: what it is told of the computer it
//! chooses on, and where what is chosen on it goes. How each use opens it
//! is written at the head of `app/agent_picker.rs`.
use super::*;
use crate::app::agent_picker::{AgentPicker, Chosen, Outcome};
use crate::app::new_tab::Offers;

impl Viewer {
    /// Opens the picker in *choose*, as the composer of new work does:
    /// under `under`, flush with its left edge, on what is chosen now, for
    /// the computer `connection` is. Each change comes back through
    /// `agent_chosen`; Return, Esc or a press outside closes it.
    pub(super) fn choose_agent(&mut self, view: View, connection: &Connection, under: Rect, chosen: &Chosen) {
        view.request_frame();
        let offers = self.offers_of(connection);
        self.finding = None;
        self.new_tab_card = None;
        self.agent_picker = Some(AgentPicker::choose(view, connection.clone(), offers, under, chosen));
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
        match event {
            Event::Wake => {
                if picker.poll(view) {
                    view.request_frame();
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
            Outcome::Agents => {
                self.close_agent_picker(view);
                self.open_agents_card(view);
            }
        }
        true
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
