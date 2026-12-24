//! The page of MCP servers in the window.
use super::*;

impl Viewer {
    /// Opens the page: on the computer named, or the one in front, and at
    /// what is to be shown of it.
    pub(super) fn open_mcp_page(&mut self, view: View, _computer: Option<&str>, _show: Show) {
        self.settings_section(view, "agents");
    }
}
