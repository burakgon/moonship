//! What the window does once a message was sent: it leads on to the next
//! waiting agent where that was asked for, and says so where one sent from a
//! chat out of sight has not gone.

use super::*;

impl Viewer {
    /// On from the chat a message was sent from to the next waiting agent, on
    /// any computer. None waits: it stays, and nothing is said.
    pub(super) fn sent_onward(&mut self, view: View) {
        if let Some(next) = self.onward(&[], false) {
            self.go_onward(view, next);
        }
    }

    /// Says that what was sent in a conversation has not gone, and why: it
    /// stands in its field, which says the same where that is in sight.
    pub(super) fn message_stays(&mut self, view: View, computer: &str, id: u32, why: &str) {
        let Some(route) = self.route_of(computer) else { return };
        if route.same(&self.connection) && self.panes.iter().any(|pane| pane.id == id && pane.talk) {
            return;
        }
        let name = self.sleeper_name(&route, id);
        self.toast_failed(view, format!("Your message in “{name}” has not gone. {why}"));
    }
}
