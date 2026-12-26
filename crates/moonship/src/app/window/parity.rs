//! The panels of an agent's own in the window (0.29, part `parity`): from
//! the View menu and the Command Palette for the chat in front; the line
//! above a chat's field opens them too (0.30). The panels are
//! `app::talk::panels`.

use super::*;

impl Viewer {
    /// A View menu's panel, over the field of the chat in front.
    pub(super) fn agent_panel(&mut self, view: View, command: Command) {
        let of = match command {
            Command::AgentStatus => crate::app::talk::panels::STATUS,
            Command::AgentContext => crate::app::talk::panels::CONTEXT,
            Command::McpServers => crate::app::talk::panels::MCP,
            Command::MemoryFiles => crate::app::talk::panels::MEMORY,
            Command::AgentPermissions => crate::app::talk::panels::RULES,
            Command::SubAgents => crate::app::talk::panels::AGENTS,
            Command::AgentTodos => crate::app::talk::panels::TODOS,
            Command::AgentReview => crate::app::talk::panels::REVIEW,
            _ => return,
        };
        let Some(id) = self.bar.as_ref().and_then(Bar::focus) else { return };
        self.open_panel(view, id, of);
    }

    /// Opens panel `of` in the chat of Terminal `id`, or says why not: in
    /// the chat's own line where there is a chat (0.30). A chat that shows
    /// its Terminal shows as a chat first.
    pub(super) fn open_panel(&mut self, view: View, id: u32, of: &'static str) {
        let shows = self.bar.as_ref().and_then(|bar| self.talks.shows(&self.connection, bar, id));
        if shows == Some(false) {
            self.show_form(view, id, true);
        }
        match self.talks.panel(&self.connection, id, of) {
            Ok(()) => view.request_frame(),
            Err(why) => self.tell_failure(view, why),
        }
    }

    /// Opens the page where a person signs an agent of `route`'s computer in
    /// to an MCP server, as any link beside Terminal `beside`. Where that is
    /// another computer the browser comes back to this one, whose port leads
    /// there. Whether it finds its way back by itself: where it does not, the
    /// person pastes the address it ended on.
    pub(super) fn open_sign_in(&mut self, view: View, route: &Connection, beside: Option<u32>, url: &str) -> bool {
        self.open_link(view, beside, url);
        // After the link, which may have led the port to the computer in sight.
        !route.remote() || crate::app::forwards::with(|open| open.lead(route, url))
    }

    /// A file of this computer outside a chat's folder, opened from a panel
    /// as text: in the system's text editor, never by the program the
    /// system would hand it to, which may run it. Shown in its folder
    /// where there is no text editor to name.
    pub(super) fn read_as_text(&mut self, path: &str) {
        if self.control {
            self.links_opened.push(format!("text {path}"));
            return;
        }
        if !std::path::Path::new(path).is_absolute() {
            return;
        }
        if cfg!(target_os = "macos") {
            let opened = std::process::Command::new("/usr/bin/open").arg("-t").arg(path).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
            match opened {
                // Waited for away from the window, which never waits.
                Ok(mut child) => drop(std::thread::Builder::new().name("open-text".into()).spawn(move || child.wait())),
                Err(reason) => eprintln!("moonship: {reason}"),
            }
        } else if let Err(reason) = native::show_file(path) {
            eprintln!("moonship: {reason}");
        }
    }
}
