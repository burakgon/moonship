//! The usage popover in the window: opened by a chip of the bar at the
//! window's bottom, or by its last one, `+N`, over the bar.
use super::*;
use crate::app::agents::Show;
use crate::app::agents::usage::{Outcome, Popover};

impl Viewer {
    /// Opens the popover over the chip of the plan at `at` among the bar's,
    /// or over `+N`: open, it points at that chip.
    pub(super) fn open_usage(&mut self, view: View, at: Option<usize>) {
        let Some(bar) = &self.bar else { return };
        let foot = &bar.foot;
        let Some(anchor) = (match at {
            Some(at) => foot.chip(at),
            None => foot.more_chip(),
        }) else {
            return;
        };
        let pressed = match at {
            Some(at) => foot.plan_id(at),
            None => None,
        };
        let (size, scale) = (self.size, self.glyphs.scale);
        view.request_frame();
        if let Some(popover) = &mut self.usage_popover {
            popover.point(pressed, anchor, size, scale);
            popover.chips = foot.chips();
            return;
        }
        let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
        let computer = self.connection.name().to_owned();
        let title = if computer == "local" { here.to_owned() } else { computer.clone() };
        let profiles = bar.projects.profiles.clone().filter(|_| bar.projects.ready).unwrap_or_default();
        let mut popover = Popover::new(computer, title, self.connection.clone(), profiles, pressed, anchor, foot.top());
        popover.chips = foot.chips();
        popover.reveal(size, scale);
        self.usage_popover = Some(popover);
    }

    pub(super) fn usage_input(&mut self, view: View, event: &Event) -> bool {
        let Some(popover) = &mut self.usage_popover else { return false };
        match event {
            Event::Key(_) | Event::Mouse(_) | Event::Scroll(_) | Event::Left => {}
            Event::Command(_) => {
                self.usage_popover = None;
                view.request_frame();
                return false;
            }
            _ => return false,
        }
        let taken = !matches!(event, Event::Key(_)) || matches!(event, Event::Key(key) if key.code == 0x35);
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
                let ids: Vec<String> = self.bar.as_ref().and_then(|bar| bar.projects.profiles.as_ref()).map(|profiles| profiles.iter().map(|profile| profile.id.clone()).collect()).unwrap_or_default();
                popover.connection.ask_usage(&ids, &view.waker(), true);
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
                let computer = popover.computer.clone();
                let profile = self.bar.as_ref().and_then(|bar| bar.projects.profiles.as_ref()).and_then(|profiles| profiles.iter().find(|profile| profile.id == id)).cloned();
                self.usage_popover = None;
                if let Some(profile) = profile {
                    self.sign_in_on(view, &computer, &profile);
                }
                view.request_frame();
                true
            }
        }
    }

    /// Puts it away where the computer in front is another.
    pub(super) fn tend_usage(&mut self) {
        if self.usage_popover.as_ref().is_some_and(|popover| popover.computer != self.connection.name()) {
            self.usage_popover = None;
        }
        let (size, scale) = (self.size, self.glyphs.scale);
        if let Some(popover) = &mut self.usage_popover {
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
