//! Sidebar navigation is independent from the terminal viewport and connection.
//! A live terminal can refresh, resize or disconnect in the middle of a click.
use super::*;

impl Viewer {
    pub(super) fn main_workspace(&self) -> Rect {
        self.bar.as_ref().map(Bar::main_area).unwrap_or(Rect {
            x: 0,
            y: 0,
            width: self.size.0 as i32,
            height: self.size.1 as i32,
        })
    }

    fn has_dialog(&self) -> bool {
        self.closing.is_some()
            || self.hooking.is_some()
            || self.renaming.is_some()
            || self.screen.is_some()
            || self.switching.is_some()
            || self.computers.is_some()
            || self.workspaces.as_ref().is_some_and(|w| w.visible)
            || self.changes.is_some()
            || self.files.is_some()
    }

    pub(super) fn navigating(&self, event: &Event) -> bool {
        if self.has_dialog() || self.inbox.as_ref().is_some_and(|i| i.visible) {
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
                                    | Button::Computers
                                    | Button::Terminals
                            )
                        )
                    })
            }
            Event::Command(n) => matches!(
                Command::numbered(*n),
                Some(
                    Command::OpenFile
                        | Command::AgentInbox
                        | Command::AgentTab
                        | Command::NewTask
                        | Command::Settings
                        | Command::Review
                        | Command::Workspaces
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
        }
    }

    pub(super) fn navigation_input(&mut self, view: View, event: &Event) -> bool {
        if self.has_dialog()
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
