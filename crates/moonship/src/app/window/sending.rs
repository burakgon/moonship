//! What becomes of a message sent from a chat that is not in front.

use super::*;

impl Viewer {
    /// Says that what was sent in a conversation out of sight has not gone,
    /// and why: it stands in its field still.
    pub(super) fn message_stays(&mut self, view: View, computer: &str, id: u32, why: &str) {
        let Some(route) = self.route_of(computer) else { return };
        let name = self.sleeper_name(&route, id);
        self.toast_failed(view, format!("Your message in “{name}” has not gone. {why}"));
    }
}
