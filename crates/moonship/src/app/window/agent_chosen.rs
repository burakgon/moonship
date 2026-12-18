//! Where what the agent picker chose in *choose* goes. The page where new
//! work starts fills this in; the picker's builder leaves it as it is.
use super::*;
use crate::app::agent_picker::Chosen;

impl Viewer {
    /// Something else is chosen in the picker the composer of new work
    /// opened: all that is chosen now, which the page takes.
    pub(super) fn agent_chosen(&mut self, view: View, chosen: &Chosen) {
        self.page_chose(view, chosen);
    }
}
