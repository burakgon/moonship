//! The MCP Servers page in the window: the computers it shows, the menus it
//! opens, what is asked over it, and the browser a sign-in goes on in.
use super::confirm::Matter;
use super::menu::{Menu, Offer};
use super::*;
use crate::app::mcp_page::{Asks, Do, Known, Outcome, pretend};
use crate::app::projects_page::title_of;
use crate::app::settings_screen::{Place, Section};

/// What is asked over the page.
pub(super) enum Asked {
    /// Whether agents with lists of their own are to have servers there.
    Own(Asks),
    /// A server to remove, by its computer's name and its own.
    Remove(String, String),
}

impl Viewer {
    /// Opens the page: on the computer named, or the one in front, and at
    /// what is to be shown of it. Closed, it leaves the window as it was.
    pub(super) fn open_mcp_page(&mut self, view: View, computer: Option<&str>, show: Show) {
        if !self.main() {
            let computer = computer.map(str::to_owned);
            return self.have_main(view, true, move |main, view| main.open_mcp_page(view, computer.as_deref(), show));
        }
        if self.settings_page().is_none_or(|(section, _)| section != Section::Mcp) {
            self.settings_section(view, "mcp-servers");
        }
        self.agent_picker = None;
        self.finding = None;
        self.pressed = None;
        self.forget_pointer(view);
        self.tend_settings_pages(view);
        self.mcp_page.go_to(computer, show, &view.waker());
        view.request_frame();
    }

    /// Keeps the page in its place in Settings; `place` is none where
    /// Settings shows another section, or is not there.
    pub(super) fn tend_mcp_in_settings(&mut self, view: View, place: Option<Place>) {
        match (self.mcp_page.inside.is_some(), place.is_some()) {
            (false, true) => self.mcp_page.show(self.mcp_computers(), &view.waker()),
            (true, true) => self.mcp_page.go_on(self.mcp_computers(), &view.waker()),
            (true, false) => self.mcp_page.leave(&view.waker()),
            (false, false) => {}
        }
        self.mcp_page.inside = place;
    }

    /// The lists of these computers, by name, for the Agents page to say
    /// which servers each agent is given.
    pub(super) fn read_mcp_for_agents(&mut self, view: View, of: &[String]) {
        let mut computers = self.mcp_computers();
        computers.retain(|computer| of.contains(&computer.name));
        self.mcp_page.read_for(computers, &view.waker());
    }

    /// The computers of the page: the one in front first, then this one, then
    /// the others whose lists are there.
    fn mcp_computers(&self) -> Vec<Known> {
        let routes = self.fleet.routes();
        let ready: Vec<(&str, &Bar)> = self.fleet.ready_bars().filter(|(name, _)| *name != self.connection.name()).collect();
        let mut others: Vec<(&Connection, Option<&Bar>)> = routes.iter().filter_map(|route| Some((route, Some(ready.iter().find(|(name, _)| *name == route.name())?.1)))).collect();
        others.sort_by_key(|(route, _)| route.name() != "local");
        let known = |(route, bar): (&Connection, Option<&Bar>)| {
            // This computer's list is read here, whatever its Core is.
            let asked = if route.remote() { bar.filter(|bar| bar.projects.ready).map(|bar| bar.projects.profiles.is_some()) } else { Some(true) };
            Known { name: route.name().to_owned(), title: title_of(route), connection: route.clone(), asked }
        };
        std::iter::once((&self.connection, self.bar.as_ref())).chain(others).map(known).collect()
    }

    /// What goes on without a press: answers that came, also to a page that
    /// is not shown any more, and a question that came with one.
    pub(super) fn mcp_input(&mut self, view: View, event: &Event) -> bool {
        match event {
            Event::Wake => {
                let (changed, outcomes) = self.mcp_page.poll(&view.waker());
                for outcome in outcomes {
                    self.mcp_outcome(view, outcome);
                }
                if changed || self.mcp_page.inside.is_some() {
                    view.request_frame();
                }
                self.wake_for_mcp(view);
            }
            // Another window may have changed a list meanwhile, or a shell.
            Event::Focus(true) if self.mcp_page.inside.is_some() => self.mcp_page.look(&view.waker()),
            Event::Frame if self.mcp_page.inside.is_some() && self.confirmation.is_none() && self.floating.menu.is_none() => {
                if let Some((asks, question)) = self.mcp_page.next_question() {
                    self.ask(view, Matter::Mcp(Asked::Own(asks)), question);
                }
            }
            _ => {}
        }
        false
    }

    /// Before the window quits, what was typed on the page is kept, and what
    /// is on its way gets there.
    pub(super) fn settle_mcp(&mut self, view: View) {
        for outcome in self.mcp_page.settle(Instant::now() + super::closing::LAST_WORD, &view.waker()) {
            self.mcp_outcome(view, outcome);
        }
    }

    /// The page says some things only after a while, and others only so
    /// long.
    fn wake_for_mcp(&self, view: View) {
        if let Some(at) = self.mcp_page.wake_at() {
            view.waker().wake_after(at.saturating_duration_since(Instant::now()) + Duration::from_millis(5));
        }
    }

    /// What Settings gives the page: what is pressed in its place, and the
    /// keys.
    pub(super) fn mcp_page_input(&mut self, view: View, event: &Event) -> bool {
        match event {
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::CloseTerminal) => {
                    self.close_settings(view, false);
                    return true;
                }
                Some(Command::SelectAll) => {
                    self.mcp_page.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                _ => return false,
            },
            Event::Copy if self.mcp_page.copies() => {}
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Left => {}
            _ => return false,
        }
        let outcome = self.mcp_page.input(view, event, self.size, self.glyphs.scale);
        self.copy_told(view, event);
        self.mcp_outcome(view, outcome);
        self.wake_for_mcp(view);
        view.request_frame();
        true
    }

    fn mcp_outcome(&mut self, view: View, outcome: Outcome) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_settings(view, false),
            Outcome::HeadMore(under) => {
                let mut menu = Menu::new();
                menu.add("Add a Server…", Offer::Mcp(Do::Add));
                self.offer_at(view, menu, Some(under));
                self.menu_to_end(under);
            }
            Outcome::Row => {
                let (name, jobs) = self.mcp_page.row_jobs(self.size, self.glyphs.scale);
                let mut menu = Menu::new();
                menu.caption(&name);
                for (words, spot, removes) in jobs {
                    if removes {
                        menu.rule();
                    }
                    menu.add(words, Offer::Mcp(Do::Press(spot)));
                    if removes {
                        menu.danger();
                    }
                }
                self.offer_at(view, menu, None);
            }
            Outcome::Choose { under, ends, which } => {
                let mut menu = Menu::new();
                for (words, what) in which {
                    menu.add(words, Offer::Mcp(what));
                }
                self.offer_at(view, menu, Some(under));
                if ends {
                    self.menu_to_end(under);
                }
            }
            Outcome::Remove(computer, server) => {
                if let Some(question) = self.mcp_page.removal(&computer, &server) {
                    self.ask(view, Matter::Mcp(Asked::Remove(computer, server)), question);
                }
            }
            Outcome::Ask(asks) => {
                if let Some(question) = self.mcp_page.question(&asks) {
                    self.ask(view, Matter::Mcp(Asked::Own(asks)), question);
                }
            }
            Outcome::Browser { computer, server, agent, url } => {
                let Some(route) = self.mcp_page.way_to(&computer) else { return };
                let comes_back = self.open_sign_in(view, &route, None, &url);
                self.mcp_page.sign_in_opened(&computer, &server, &agent, comes_back);
            }
            Outcome::Copy(text) => self.copy_and_say(view, &text),
            Outcome::Failed(why) => self.toast_failed(view, why),
        }
    }

    /// Does what a menu of the page chose.
    pub(super) fn mcp_offer(&mut self, view: View, what: Do) {
        let outcome = self.mcp_page.chose(what, view, self.size, self.glyphs.scale);
        self.mcp_outcome(view, outcome);
        self.wake_for_mcp(view);
        view.request_frame();
    }

    /// What was asked over the page is answered. Don't Add is an answer,
    /// too: it is kept, and not asked again.
    pub(super) fn mcp_answered(&mut self, view: View, asked: Asked, yes: bool) {
        match asked {
            Asked::Own(asks) => self.mcp_page.answered(&asks, yes, &view.waker()),
            Asked::Remove(computer, server) if yes => self.mcp_page.remove(&computer, &server, &view.waker()),
            Asked::Remove(..) => {}
        }
        view.request_frame();
    }

    pub(super) fn draw_mcp_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if self.mcp_page.inside.is_none() {
            return;
        }
        let step = self.bar.as_ref().map_or(0, Bar::step);
        if let Some(at) = self.mcp_page.draw(self.size, self.glyphs.scale, step, &self.theme, over) {
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_mcp_page(&self) -> String {
        if self.mcp_page.inside.is_some() { self.mcp_page.describe(self.size, self.glyphs.scale) } else { String::new() }
    }

    /// The control seam's `mcp-answers FOLDER`: the page's computers answer
    /// what lies there, by the word asked, till `mcp-answers` alone.
    pub(super) fn obey_mcp(&mut self, view: View, words: &[&str]) {
        pretend((!words.is_empty()).then(|| PathBuf::from(words.join(" "))));
        self.mcp_page.look(&view.waker());
    }
}
