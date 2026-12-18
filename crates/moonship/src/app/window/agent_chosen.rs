//! Where what the agent picker chose in *choose* goes. The page where new
//! work starts fills this in; the picker's builder leaves it as it is.
use super::*;
use crate::app::agent_picker::Chosen;

impl Viewer {
    /// Something else is chosen in the picker the composer of new work
    /// opened: all that is chosen now. Empty until the page takes it.
    pub(super) fn agent_chosen(&mut self, _view: View, _chosen: &Chosen) {}
}
