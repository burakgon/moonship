//! The usage card in the window: opened by the bar's account at the
//! window's bottom, over the bar, on the computer in front (0.31).
use super::*;
use crate::app::agents::Show;
use crate::app::agents::usage::{Outcome, Place, Popover};

/// The computer as the list calls it.
fn title_of(connection: &Connection) -> String {
    let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
    if connection.name() == "local" { here.to_owned() } else { connection.name().to_owned() }
}

impl Viewer {
    /// The computers the card can show: the one in front first, then the
    /// others as the list has them.
    fn usage_places(&self) -> Vec<Place> {
        let mut places = Vec::new();
        if let Some(bar) = &self.bar {
            let profiles = bar.projects.profiles.clone().filter(|_| bar.projects.ready);
            places.push(Place { computer: self.connection.name().to_owned(), title: title_of(&self.connection), connection: self.connection.clone(), profiles: Some(profiles.unwrap_or_default()), online: true });
        }
        for (name, connection, bar, online) in self.fleet.every_bar() {
            if name == self.connection.name() {
                continue;
            }
            // A Core of before 0.25 tells no profiles.
            let profiles = bar.projects.profiles.clone().filter(|_| bar.projects.ready);
            places.push(Place { computer: name.to_owned(), title: title_of(connection), connection: connection.clone(), profiles, online });
        }
        places
    }

    /// Opens the card over the bar's account, lit on the account of the
    /// plan at `at`: open, it points at it.
    pub(super) fn open_usage(&mut self, view: View, at: Option<usize>) {
        let Some(bar) = &self.bar else { return };
        let foot = &bar.foot;
        let Some(anchor) = foot.more_chip().or_else(|| at.and_then(|at| foot.chip(at))) else { return };
        let pressed = at.and_then(|at| foot.plan_id(at));
        let (size, scale) = (self.size, self.glyphs.scale);
        let chips = foot.chips();
        view.request_frame();
        if let Some(popover) = &mut self.usage_popover {
            popover.point(pressed, anchor, size, scale);
            popover.chips = chips;
            return;
        }
        let mut popover = Popover::new(self.usage_places(), 0, pressed, self.settings.usage_used, anchor, foot.top());
        popover.chips = chips;
        popover.reveal(size, scale);
        self.usage_popover = Some(popover);
    }

    /// Opens it on the plan of the account that answers in the chat of `id`;
    /// where the bar is put away, the chat's own panel says it.
    pub(super) fn open_plans(&mut self, view: View, id: u32) {
        let Some(bar) = &self.bar else { return };
        if bar.foot.more_chip().is_none() {
            return self.open_panel(view, id, crate::app::talk::panels::STATUS);
        }
        let plan = bar.profile_of(id).map(|profile| if profile.usage_of.is_empty() { &profile.id } else { &profile.usage_of });
        let at = (0..).map_while(|at| bar.foot.plan_id(at)).position(|of| Some(&of) == plan);
        self.open_usage(view, at);
    }

    pub(super) fn usage_input(&mut self, view: View, event: &Event) -> bool {
        let Some(popover) = &mut self.usage_popover else { return false };
        match event {
            Event::Key(_) | Event::Mouse(_) | Event::Scroll(_) | Event::Left => {}
            // Close Tab closes the card alone, and no tab behind it.
            Event::Command(number) => {
                self.usage_popover = None;
                view.request_frame();
                return Command::numbered(*number) == Some(Command::CloseTerminal);
            }
            _ => return false,
        }
        let taken = !matches!(event, Event::Key(_)) || matches!(event, Event::Key(key) if key.code == 0x35);
        let ids = |popover: &Popover| -> Vec<String> { popover.place().profiles.as_deref().unwrap_or_default().iter().map(|profile| profile.id.clone()).collect() };
        match popover.input(event, self.size, self.glyphs.scale, view) {
            Outcome::Stay => taken,
            Outcome::Through => false,
            Outcome::Close => {
                self.usage_popover = None;
                native::set_pointer(Pointer::Arrow);
                view.request_frame();
                true
            }
            Outcome::Refresh => {
                popover.connection().ask_usage(&ids(popover), &view.waker(), true);
                view.request_frame();
                true
            }
            // Another computer: its accounts, as its Core reads them.
            Outcome::Chose => {
                if popover.place().online {
                    popover.connection().ask_usage(&ids(popover), &view.waker(), false);
                }
                view.request_frame();
                true
            }
            // Left or Used: the bar says the same, and it is kept.
            Outcome::Shows(used) => {
                let _ = self.write_setting(view, "usage-shows", if used { "used" } else { "left" });
                view.request_frame();
                true
            }
            Outcome::Account(id) => {
                self.open_agents(view, Show::Account(id));
                true
            }
            Outcome::Agents => {
                self.open_agents(view, Show::First);
                true
            }
            // In a Terminal on its computer, where it signs in as it does by
            // itself, as Sign In… on the Agents page.
            Outcome::SignIn(id) => {
                let computer = popover.computer().to_owned();
                let profile = popover.place().profiles.as_deref().unwrap_or_default().iter().find(|profile| profile.id == id).cloned();
                self.usage_popover = None;
                if let Some(profile) = profile {
                    self.sign_in_on(view, &computer, &profile);
                }
                view.request_frame();
                true
            }
        }
    }

    /// Puts it away where the computer in front is another than the one it
    /// opened on.
    pub(super) fn tend_usage(&mut self) {
        if self.usage_popover.as_ref().is_some_and(|popover| popover.places.first().is_none_or(|first| first.computer != self.connection.name())) {
            self.usage_popover = None;
        }
        let (size, scale) = (self.size, self.glyphs.scale);
        if let Some(popover) = &mut self.usage_popover {
            // Over the bar where it is now: the window can have changed its
            // size.
            if let Some(foot) = self.bar.as_ref().map(|bar| &bar.foot)
                && let Some(anchor) = foot.more_chip()
            {
                popover.stand(anchor, foot.top());
                popover.chips = foot.chips();
            }
            popover.used = self.settings.usage_used;
            popover.keep(size, scale);
        }
    }

    pub(super) fn draw_usage(&self, over: &mut Vec<Mark<'_>>) {
        if let Some(popover) = &self.usage_popover {
            popover.draw(self.size, self.glyphs.scale, &self.theme, over);
        }
    }

    pub(super) fn describe_usage(&self) -> String {
        self.usage_popover.as_ref().map(|popover| popover.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}
