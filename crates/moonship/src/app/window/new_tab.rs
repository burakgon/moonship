//! The card of a new tab in the window: what it is told of the computer in
//! front, and where what is chosen on it goes.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::new_tab::{Came, Line, NewTab, Offers, Outcome, Start};

impl Viewer {
    /// Opens the card under `under`, the "+" pressed, or in the middle; or
    /// puts it away where it shows already.
    pub(super) fn open_new_tab_card(&mut self, view: View, under: Option<Rect>) {
        view.request_frame();
        if self.new_tab_card.take().is_some() {
            return;
        }
        let Some(offers) = self.new_tab_offers() else { return };
        let last = self.started_last.get(self.connection.name()).cloned();
        self.finding = None;
        self.new_tab_card = Some(NewTab::open(view, self.connection.clone(), offers, last.as_deref(), under));
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// What a new tab can be on the computer in front, as the menu of "+"
    /// offered it before the card.
    fn new_tab_offers(&self) -> Option<Offers> {
        let projects = &self.bar.as_ref()?.projects;
        let agents: Vec<agents::Agent> = agents::OFFERED.into_iter().filter(|agent| self.connection.available(*agent)).collect();
        Some(Offers {
            profiles: projects.profiles.clone().filter(|_| projects.ready),
            resume: !agents.is_empty() && projects.conversations,
            agents,
            chats: projects.chat_agents.clone(),
            browser: self.has_browser(),
        })
    }

    pub(super) fn close_new_tab_card(&mut self, view: View) {
        self.new_tab_card = None;
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    /// The list of projects came, or changed, while the card shows: it
    /// offers what the computer tells now.
    pub(super) fn new_tab_listed(&mut self, view: View) {
        if self.new_tab_card.is_none() {
            return;
        }
        let Some(offers) = self.new_tab_offers() else { return };
        if let Some(card) = &mut self.new_tab_card {
            card.listed(view, offers);
            view.request_frame();
        }
    }

    /// The card hangs from the "+" it was opened under, wherever the strip
    /// has it since: a title that changes moves it.
    pub(super) fn follow_plus(&mut self) {
        let plus = self.bar.as_ref().and_then(|bar| bar.place_of(Button::Add));
        if let Some(card) = &mut self.new_tab_card {
            card.follow(plus);
        }
    }

    pub(super) fn new_tab_input(&mut self, view: View, event: &Event) -> bool {
        self.follow_plus();
        let Some(card) = &mut self.new_tab_card else { return false };
        // What it offers is of the computer it opened on.
        if !card.connection.same(&self.connection) {
            self.close_new_tab_card(view);
            return false;
        }
        match event {
            Event::Wake => {
                match card.poll(view) {
                    Came::Nothing => {}
                    Came::Changed => view.request_frame(),
                    Came::Send(start) => self.send_start(view, start),
                    Came::Opened(id, start) => {
                        self.started_last.insert(self.connection.name().to_owned(), start.profile.clone());
                        self.close_new_tab_card(view);
                        self.set_aside();
                        self.go_to_opened(view, start.title, id);
                        self.card_started();
                    }
                }
                view.request_frame();
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    card.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::CloseTerminal | Command::NewTabCard) => {
                    self.close_new_tab_card(view);
                    return true;
                }
                // A history is never emptied out of sight.
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) | None => return false,
                Some(_) => {
                    self.close_new_tab_card(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        let outcome = card.input(view, event, self.size, self.glyphs.scale, self.settings.chat);
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_new_tab_card(view),
            Outcome::Start(start) if !start.first.is_empty() => {
                if let Some(card) = &mut self.new_tab_card {
                    card.change_first(view, start);
                }
            }
            Outcome::Start(start) => self.send_start(view, start),
            Outcome::Agent(agent) => {
                self.close_new_tab_card(view);
                self.set_aside();
                self.open_agent(view, agent);
            }
            Outcome::Command(command) => {
                self.close_new_tab_card(view);
                self.handle(view, Event::Command(command as isize));
            }
            Outcome::OpenAs(chat) => self.set_open_as(view, chat),
            Outcome::Menu(line, under) => self.new_tab_menu(view, line, under),
            Outcome::Agents => {
                self.close_new_tab_card(view);
                self.open_agents_card(view);
            }
        }
        true
    }

    /// Starts a profile on the computer in front, in the workspace in
    /// front, as an agent in a new tab is started. One from the options
    /// leaves the card in front until the computer answers, and what it
    /// refuses stays there.
    fn send_start(&mut self, view: View, start: Start) {
        let Some(bar) = &self.bar else { return };
        let workspace = bar.focus().and_then(|id| bar.projects.workspace(id)).filter(|_| bar.projects.ready).cloned();
        let (_, folder, env) = self.connection.shell(&self.settings);
        let Some(request) = self.agent_request(workspace, start.argv.clone(), folder, env) else { return };
        // One from the options counts once its computer said yes.
        if start.stays {
            let (tx, answer) = mpsc::channel();
            self.card_starts(&request);
            let sent = self.requests.send((request, Some(Asker::Opened(tx)))).is_ok();
            if let Some(card) = &mut self.new_tab_card {
                match sent {
                    true => card.wait(answer, start),
                    false => card.failed("Could not open terminal.".into()),
                }
            }
            view.request_frame();
            return;
        }
        self.close_new_tab_card(view);
        self.set_aside();
        let answer = self.begin_opening_profile(view, start.title, start.profile);
        self.opening_for(&request);
        if self.requests.send((request, Some(Asker::Opened(answer)))).is_err() {
            self.opening_failed(view, "Could not open terminal.");
        }
    }

    /// The values of a line of the card's options, under it.
    fn new_tab_menu(&mut self, view: View, line: Line, under: Rect) {
        let Some(card) = &self.new_tab_card else { return };
        let choices = card.choices(line);
        if choices.is_empty() {
            return;
        }
        let mut menu = Menu::new();
        for (says, holds, value) in choices {
            menu.choose(says, holds, Offer::StartOption(line, value));
        }
        self.offer_at(view, menu, Some(under));
    }

    /// A value chosen in such a menu.
    pub(super) fn new_tab_option(&mut self, view: View, line: Line, value: String) {
        if let Some(card) = &mut self.new_tab_card {
            card.set(line, value);
            view.request_frame();
        }
    }

    pub(super) fn draw_new_tab_card(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(card) = &self.new_tab_card {
            let at = card.draw(self.size, self.glyphs.scale, &self.theme, self.settings.chat, over);
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_new_tab_card(&self) -> String {
        self.new_tab_card.as_ref().map(|card| card.describe(self.size, self.glyphs.scale, self.settings.chat)).unwrap_or_default()
    }
}
