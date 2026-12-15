//! Sidebar navigation is independent from the terminal viewport and connection.
//! A live terminal can refresh, resize or disconnect in the middle of a click.
use super::*;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Spot {
    pub terminal: u32,
    pub document: Option<u64>,
}

impl Viewer {
    /// Record the result of a gesture, once both the terminal and the
    /// document have settled. Parking an editor on mouse-down must not
    /// insert a visit to the covered terminal behind it.
    pub(super) fn remember_location(&mut self, view: View) {
        let document = self.active_document();
        let (pressing, tool) = (self.pressing(), self.tool_in_front());
        let Some(bar) = &mut self.bar else { return };
        if !pressing && !tool
            && self.files.as_ref().is_none_or(|f| f.path().is_some())
            && let Some(terminal) = bar.selection()
        {
            self.trail.visit(Spot {terminal, document});
        }
        let history = self.trail.directions();
        if bar.history != history {
            bar.history = history;
            view.request_frame();
        }
    }

    pub(super) fn restore_workspace(&mut self, view: View, id: u32) {
        if let Some(key) = self.trail.recent(|s| s.terminal == id).and_then(|s| s.document) {
            self.show_document(view,key);
        }
    }

    pub(super) fn navigate(&mut self, view: View, by: isize) {
        while let Some(spot) = self.trail.step(by) {
            let Some(bar) = &self.bar else { return };
            if !bar.has_terminal(spot.terminal) || !self.reachable(spot) {
                continue;
            }
            self.park_editor();
            self.look_at(view, spot.terminal);
            if let Some(key) = spot.document {
                self.show_document(view,key);
            }
            break;
        }
    }

    pub(super) fn main_workspace(&self) -> Rect {
        self.bar.as_ref().map(Bar::main_area).unwrap_or(Rect {
            x: 0,
            y: 0,
            width: self.size.0 as i32,
            height: self.size.1 as i32,
        })
    }

    /// Whether a button, a row or an edge is held down.
    pub(super) fn pressing(&self) -> bool {
        self.pressed.is_some()
            || self.pressed_tool.is_some()
            || self.project_actions.pressed.is_some()
            || self.fleet.pressing()
            || self.bar.as_ref().is_some_and(Bar::dragging)
    }

    /// Whether something is in front that goes away again: a page, a card,
    /// a question. A file or a review is a place of its own.
    pub(super) fn tool_in_front(&self) -> bool {
        self.pages.visible()
            || self.workspaces.as_ref().is_some_and(|w| w.visible)
            || self.inbox.as_ref().is_some_and(|i| i.visible)
            || self.computers.is_some()
            || self.screen.is_some()
            || self.switching.is_some()
            || self.renaming.is_some()
            || self.hooking.is_some()
            || self.closing.is_some()
            || self.notes.is_some()
            || self.confirmation.is_some()
    }

    pub(super) fn has_dialog(&self) -> bool {
        self.confirmation.is_some()
            || self.notes.is_some()
            || self.closing.is_some()
            || self.hooking.is_some()
            || self.renaming.is_some()
            || self.screen.is_some()
            || self.switching.is_some()
            || self.computers.is_some()
            || self.workspaces.as_ref().is_some_and(|w| w.visible)
            || self.changes.is_some()
            || self.files.is_some()
    }

    pub(super) fn blocking_dialog(&self) -> bool {
        self.has_dialog() && self.files.as_ref().is_none_or(|file| !file.can_switch())
            && self.changes.as_ref().is_none_or(|changes| !changes.can_switch())
    }

    pub(super) fn navigating(&self, event: &Event) -> bool {
        if self.pages.visible() || self.has_dialog() || self.inbox.as_ref().is_some_and(|i| i.visible) {
            return true;
        }
        match event {
            Event::Mouse(m) => {
                self.pressed_tool.is_some()
                    || self.bar.as_ref().is_some_and(|b| {
                        matches!(
                            b.button_at(m.x, m.y),
                            Some(
                                Button::Tool(_)
                                    | Button::Agents(_)
                                    | Button::Review(_)
                                    | Button::Workspaces(_)
                                    | Button::Commands
                                    | Button::Update
                                    | Button::Computers
                                    | Button::Terminals
                            )
                        )
                    })
            }
            Event::Command(n) => matches!(
                Command::numbered(*n),
                Some(
                    Command::WhatsNew
                        | Command::CheckForUpdates
                        | Command::Projects
                        | Command::TerminalList
                        | Command::Board
                        | Command::Tasks
                        | Command::Bots
                        | Command::OpenFile
                        | Command::AgentInbox
                        | Command::AgentTab
                        | Command::NewTask
                        | Command::Settings
                        | Command::Review
                        | Command::Workspaces
                        | Command::NewWorkspace
                        | Command::DevelopmentServers
                        | Command::ForwardedPorts
                        | Command::Computers
                        | Command::Commands
                        | Command::GoToTerminal
                        | Command::PairPhone
                )
            ),
            _ => false,
        }
    }

    pub(super) fn open_task(&mut self, view: View, id: u32) {
        self.open_agent_inbox(view);
        if let Some(folder) = self.bar.as_ref().and_then(|bar| bar.works_in(id))
            && let Some(inbox) = &mut self.inbox
        {
            inbox.set_source(&self.connection, id, folder);
            inbox.new_task(view);
            inbox.started_elsewhere();
        }
    }

    pub(super) fn navigation_input(&mut self, view: View, event: &Event) -> bool {
        if self.blocking_dialog()
            || matches!(
                event,
                Event::Focus(false) | Event::Resized { .. } | Event::Command(_)
            )
        {
            self.pressed_tool = None;
            return false;
        }
        let Event::Mouse(m) = event else { return false };
        let Some(bar) = &self.bar else { return false };
        let target = bar.button_at(m.x, m.y);
        let tools = target.filter(|b| matches!(b, Button::Tool(_) | Button::Agents(_)));
        let agents = self.inbox.as_ref().is_some_and(|i| i.visible);
        if agents && m.kind == MouseKind::Moved && self.pressed_tool.is_none() {
            let sidebar = bar.owns(m.x) || target.is_some() && !bar.main_area().contains(m.x, m.y);
            if sidebar {
                self.point_bar(view, m.x, m.y);
                native::set_pointer(if target.is_some() {
                    Pointer::Link
                } else {
                    Pointer::Arrow
                });
                return true;
            }
            self.forget_pointer(view);
        }
        let target = if agents {
            tools.filter(|b| matches!(b, Button::Tool(_)))
        } else {
            tools
        };
        match m.kind {
            MouseKind::Down => {
                self.pressed_tool = None;
                if m.button == 0
                    && !(cfg!(target_os = "macos") && m.modifiers & modifiers::CONTROL != 0)
                    && let Some(button) = target
                {
                    self.pressed = None;
                    self.context = None;
                    self.pressed_tool = Some(button);
                    return true;
                }
            }
            MouseKind::Up if m.button == 0 => {
                if let Some(button) = self.pressed_tool.take() {
                    if target == Some(button) && m.clicks == 1 {
                        self.forget_pointer(view);
                        match button {
                            Button::Tool(tool) => {
                                self.handle(view, Event::Command(tool.command() as isize))
                            }
                            Button::Agents(id) => self.open_task(view, id),
                            _ => {}
                        }
                    }
                    return true;
                }
            }
            MouseKind::Moved | MouseKind::Dragged
                if self.pressed_tool.is_some()
                    || m.kind == MouseKind::Moved && target.is_some() && self.pressed.is_none() =>
            {
                self.point_bar(view, m.x, m.y);
                native::set_pointer(if target.is_some() {
                    Pointer::Link
                } else {
                    Pointer::Arrow
                });
                return true;
            }
            _ => {}
        }
        false
    }
}
