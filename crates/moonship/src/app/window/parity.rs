//! The panels of an agent's own in the window (0.29, part `parity`): from
//! the View menu and the Command Palette for the chat in front, and from a
//! chat tab's menu for its chat. The panels are `app::talk::panels`.

use super::menu::{Menu, Offer, TalkDo};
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
        let Some(id) = self.bar.as_ref().and_then(Bar::focus) else {
            return self.tell_failure(view, "Open an agent as a chat first.");
        };
        self.open_panel(view, id, of);
    }

    /// Opens panel `of` in the chat of Terminal `id`, or says why not.
    pub(super) fn open_panel(&mut self, view: View, id: u32, of: &'static str) {
        let covers = self.bar.as_ref().is_some_and(|bar| self.talks.covers(&self.connection, bar, id));
        if !covers {
            return self.tell_failure(view, "Its panels open in a chat: show the conversation as a chat first (⌥⌘T).");
        }
        match self.talks.panel(&self.connection, id, of) {
            Ok(()) => view.request_frame(),
            Err(why) => self.tell_failure(view, why),
        }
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

    /// The panels a chat has now, in its tab's menu.
    pub(super) fn panel_items(&self, menu: &mut Menu, id: u32) {
        let panels = self.talks.panels(&self.connection, id);
        if panels.is_empty() {
            return;
        }
        menu.rule();
        for (of, words) in panels {
            menu.add(words, Offer::TalkDo(id, TalkDo::Panel(of)));
        }
    }
}
