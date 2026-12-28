//! The sub-agents at work in a conversation, under its row in the list for as
//! long as the person wants them there: who they are and what each does now is
//! read from their chats, whatever is in front.

use super::menu::{Menu, Offer};
use super::*;
use crate::app::sidebar::Action;
use crate::rows::Row;

impl Viewer {
    /// Asks the chats of those in sight in the list who is at work there, and
    /// takes in what they tell. A window nobody sees asks none.
    pub(super) fn tend_teams(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let wanted = if self.on_screen(view) { bar.teams_wanted() } else { Vec::new() };
        if wanted.is_empty() && self.teams.idle() {
            return;
        }
        let wanted = wanted.into_iter().filter_map(|(computer, id, follow)| Some((self.route_of(&computer)?, id, follow))).collect();
        if self.teams.sync(view, wanted)
            && let Some(bar) = &mut self.bar
            && bar.show_teams(self.teams.told())
        {
            view.request_frame();
        }
    }

    /// Goes to a sub-agent's step in the chat of its conversation.
    pub(super) fn go_to_member(&mut self, view: View, computer: &str, terminal: u32, step: String) {
        if let Some(route) = self.route_of(computer).filter(|_| !step.is_empty()) {
            self.talks.lead_to_step(&route, terminal, step);
        }
        if !self.show_on(view, computer, terminal) {
            self.show_once_there(view, computer, terminal, false);
        }
    }

    /// Shows them under a row, or their number alone: in the menu of a row
    /// that has some.
    pub(super) fn team_item(&self, menu: &mut Menu, rows: &[(String, Row)]) {
        let [(computer, row)] = rows else { return };
        let Some((terminal, shown)) = self.bar.as_ref().and_then(|bar| bar.team_of(computer, row)) else { return };
        menu.add(if shown { "Hide Sub-agents" } else { "Show Sub-agents" }, Offer::List(Action::Team { computer: computer.clone(), terminal }));
    }
}
