//! The rail, inspector and status bar share geometry with the terminal
//! viewport. Hiding a surface removes its pointer targets too.
use super::{Bar, Button, Icon, Making, Mark, Rect, Rgb, Style, Theme, size};
use std::borrow::Cow;
use crate::app::{
    card::{Paint, tint},
    menus::Command,
    renderer::Align,
};

/// What the button for a new workspace says where its whole label has no
/// room.
pub(super) const SHORT: &str = "Workspace";
/// And the one that opens a folder, beside its icon.
pub(super) const OPEN: &str = "Open";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Agents,
    NewAgent,
    Workspaces,
    NewWorkspace,
    Files,
    Changes,
    Servers,
    Ports,
    Settings,
    Phone,
    Panel,
    Search,
    TerminalList,
    Board,
    Tasks,
    Bots,
    AddFolder,
    Back,
    Forward,
    Projects,
}

impl Tool {
    pub fn command(self) -> Command {
        match self {
            Self::Agents => Command::AgentInbox,
            Self::NewAgent => Command::NewTask,
            Self::Workspaces => Command::Workspaces,
            Self::NewWorkspace => Command::NewWorkspace,
            Self::Files => Command::OpenFile,
            Self::Changes => Command::Review,
            Self::Servers => Command::DevelopmentServers,
            Self::Ports => Command::ForwardedPorts,
            Self::Settings => Command::Settings,
            Self::Phone => Command::PairPhone,
            Self::Panel => Command::ToggleInspector,
            Self::Search => Command::GoToTerminal,
            Self::Projects => Command::Projects,
            Self::TerminalList => Command::TerminalList,
            Self::Board => Command::Board,
            Self::Tasks => Command::Tasks,
            Self::Bots => Command::Bots,
            Self::AddFolder => Command::OpenFolder,
            Self::Back => Command::NavigateBack,
            Self::Forward => Command::NavigateForward,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Agents => "Agents",
            Self::NewAgent => "New task",
            Self::Workspaces => "Workspaces",
            Self::NewWorkspace => "New workspace",
            Self::Files => "Files",
            Self::Changes => "Changes",
            Self::Servers => "Servers",
            Self::Ports => "Ports",
            Self::Settings => "Settings",
            Self::Phone => "Connect phone",
            Self::Panel => "Panel",
            Self::Search => "Search",
            Self::Projects => "Projects",
            Self::TerminalList => "Terminals",
            Self::Board => "Board",
            Self::Tasks => "Tasks",
            Self::Bots => "Bots",
            Self::AddFolder => "Open folder",
            Self::Back => "Back",
            Self::Forward => "Forward",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Self::Agents => "View agents, reply to questions and review results",
            Self::NewAgent => "Ask a question or start a new task in this project",
            Self::Workspaces => "Switch worktrees or open a folder",
            Self::NewWorkspace => "Start a separate task",
            Self::Files => "Find or edit a project file",
            Self::Changes => "Review changes and give feedback to an agent",
            Self::Servers => "Preview a running development server",
            Self::Ports => "Manage forwarded ports",
            Self::Settings => "Open Settings",
            Self::Phone => "Connect a phone with Moonship Direct",
            Self::Panel => "Show or hide the right panel",
            Self::Search => "Find a terminal or project on any computer, or a command",
            Self::Projects => "Show project folders and workspaces",
            Self::TerminalList => "Show all terminals and helpers in order",
            Self::Board => "Organize workspaces by stage",
            Self::Tasks => "GitHub issues and pull requests",
            Self::Bots => "Local bots and schedules",
            Self::AddFolder => "Open a project folder",
            Self::Back => "Navigate back",
            Self::Forward => "Navigate forward",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Agents => Icon::Agent,
            Self::NewAgent => Icon::Compose,
            Self::Workspaces => Icon::Workspace,
            Self::NewWorkspace => Icon::Plus,
            Self::Files => Icon::Folder,
            Self::Changes => Icon::Branch,
            Self::Servers => Icon::Browser,
            Self::Ports => Icon::Ports,
            Self::Settings => Icon::Settings,
            Self::Phone => Icon::Phone,
            Self::Panel => Icon::Inspector,
            Self::Search => Icon::Search,
            Self::Projects => Icon::Workspace,
            Self::TerminalList => Icon::List,
            Self::Board => Icon::Board,
            Self::Tasks => Icon::Tasks,
            Self::Bots => Icon::Bot,
            Self::AddFolder => Icon::Folder,
            Self::Back => Icon::Left,
            Self::Forward => Icon::Right,
        }
    }
}

pub(super) fn rail_width(height: i32, scale: f64) -> i32 {
    if height < (230. * scale).round() as i32 { 0 } else { (40. * scale).round() as i32 }
}

pub(super) fn list_top(height: i32, scale: f64) -> i32 {
    let points = if height < (230. * scale).round() as i32 {
        size::HEAD
    } else if height < (330. * scale).round() as i32 {
        72.
    } else if height < (370. * scale).round() as i32 {
        102.
    } else {
        138.
    };
    (points * scale).round() as i32
}

impl Bar {
    pub(super) fn list_top(&self) -> i32 {
        list_top(self.size.1 as i32, self.scale)
    }

    pub(super) fn rail_width(&self) -> i32 {
        rail_width(self.size.1 as i32, self.scale)
    }

    pub(super) fn rail(&self) -> Option<Rect> {
        let width = self.rail_width();
        let y = (36. * self.scale).round() as i32;
        (!self.shelved() && width > 0).then(|| Rect { x: 0, y, width, height: self.list_bottom() - y })
    }

    pub fn status_bar(&self) -> Option<Rect> {
        (!self.shelved()).then(|| Rect {
            x: 0,
            y: self.list_bottom(),
            width: self.size.0 as i32,
            height: self.size.1 as i32 - self.list_bottom(),
        })
    }

    pub fn inspector(&self) -> Option<Rect> {
        let px = |n: f64| (self.scale * n).round() as i32;
        let edge = self.size.0 as i32;
        let space = edge - self.side() - px(424.);
        if self.shelved() || self.inspector_hidden || space < px(220.) || self.list_bottom() < px(240.) {
            return None;
        }
        let width = space.min(px(self.inspector_width));
        Some(Rect { x: edge - width, y: 0, width, height: self.list_bottom() })
    }

    pub fn inspector_grip(&self, x: f64, y: f64) -> bool {
        self.inspector().is_some_and(|panel| {
            (x - f64::from(panel.x)).abs() < 5. * self.scale && y >= 0. && y < f64::from(panel.height)
        })
    }

    pub fn resize_inspector(&mut self, width: f64) -> bool {
        let room = f64::from(self.size.0 as i32 - self.side()) / self.scale - 424.;
        let width = width.round().clamp(220., room.clamp(220., 480.));
        if width == self.inspector_width {
            return false;
        }
        self.inspector_width = width;
        true
    }

    pub(super) fn navigation(&self) -> impl Iterator<Item = (Button, Rect)> {
        use Tool::*;
        let px = |n: f64| (self.scale * n).round() as i32;
        let mut buttons = [None; 24];
        let mut count = 0;
        let mut push = |tool, r: Rect| {
            if r.width > 0 && r.height > 0 && r.y >= 0 {
                buttons[count] = Some((Button::Tool(tool), r));
                count += 1;
            }
        };
        let side = self.side();
        let bottom = self.list_bottom();
        let right = self.size.0 as i32;
        let dock = self.inspector();
        if let Some(rail) = self.rail() {
            let r = self.button(Button::Computers);
            if r.x - 2 * r.width >= px(103.) {
                push(Back, Rect {x:r.x - 2 * r.width, ..r});
                push(Forward, Rect {x:r.x - r.width, ..r});
            }
            let square = |y| Rect { x: px(4.), y, width: px(32.), height: px(32.) };
            push(Projects, square(rail.y));
            push(Agents, square(rail.y + px(36.)));
            if rail.height >= px(190.) {
                push(Board, square(rail.y + px(72.)));
            }
            if rail.height >= px(228.) {
                push(Tasks, square(rail.y + px(108.)));
            }
            if rail.height >= px(264.) {
                push(Bots, square(rail.y + px(144.)));
            }
            if rail.height >= px(300.) {
                push(NewAgent, square(rail.y + px(180.)));
            }
            push(Settings, square(bottom - px(36.)));
            if cfg!(target_os = "macos") && rail.height >= px(160.) {
                push(Phone, square(bottom - px(72.)));
            }
            let head = self.list_top() - px(30.);
            let to = side - px(size::PAD);
            let button = |i| Rect { x: to - i * px(26.), y: head, width: px(26.), height: px(26.) };
            if head >= px(100.) {
                let start = rail.width + px(8.);
                let dropdown = Rect { x: to - px(29.), y: px(72.), width: px(29.), height: px(30.) };
                push(NewWorkspace, Rect { x: start, width: dropdown.x - start, ..dropdown });
                push(Workspaces, dropdown);
                // Without its word where the heading has no room beside it.
                let open = px(65.).max(self.open + px(27.));
                let heading = self.heading + px(4.);
                let fits = to - open - px(28.) - (rail.width + px(12.)) >= heading;
                let open = if fits { open } else { px(26.) };
                push(AddFolder, Rect { x: to - open, width: open, ..button(1) });
                push(TerminalList, Rect { x: to - open - px(28.), ..button(1) });
            } else {
                push(AddFolder, button(1));
                push(NewWorkspace, button(2));
                push(TerminalList, button(3));
            }
            if head >= px(70.) {
                push(
                    Search,
                    Rect { x: rail.width + px(8.), y: px(39.), width: side - rail.width - px(18.), height: px(26.) },
                );
            }
        }
        let tools = [Files, Changes, Servers, Ports];
        if let Some(panel) = dock {
            for (i, tool) in tools.into_iter().enumerate() {
                push(tool, Rect { x: panel.x + px(6. + i as f64 * 34.), y: px(8.), width: px(32.), height: px(30.) });
            }
            push(Panel, Rect { x: right - px(38.), y: px(8.), width: px(30.), height: px(30.) });
        } else {
            for (i, tool) in tools.into_iter().enumerate() {
                push(tool, Rect { x: right - px(154. - i as f64 * 30.), y: bottom, width: px(28.), height: px(24.) });
            }
            if self.rail().is_none() {
                push(Agents, Rect { x: right - px(184.), y: bottom, width: px(28.), height: px(24.) });
            }
            if self.inspector_hidden && right - side >= px(644.) && bottom >= px(240.) {
                push(Panel, Rect { x: right - px(34.), y: bottom, width: px(28.), height: px(24.) });
            }
        }
        let shown = !self.shelved();
        buttons.into_iter().flatten().filter(move |_| shown)
    }

    pub(super) fn navigation_counts(&self) -> (usize, usize) {
        let (mut waiting, mut active) = self.machines.agent_counts();
        for facts in self.facts.values() {
            if facts.exited.is_some() || facts.inferred {
                continue;
            }
            match facts.attention_status() {
                "blocked" | "error" => waiting += 1,
                "working" => active += 1,
                _ => {}
            }
        }
        (waiting, active)
    }

    pub(super) fn navigation_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let c = &theme.chrome;
        let scale = self.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let mut p = Paint { marks, scale };
        let accent = theme.accent();
        let line = px(0.5).max(1);
        if let Some(rail) = self.rail() {
            p.fill(rail, 0., tint(c.window, 255));
            p.fill(Rect { x: rail.width - line, width: line, ..rail }, 0., c.rule);
            let start = rail.width + px(12.);
            let end = self
                .navigation()
                .find(|(button, _)| *button == Button::Tool(Tool::TerminalList))
                .map_or(self.side(), |(_, list)| list.x)
                - px(4.);
            p.text(
                Rect { x: start, y: self.list_top() - px(30.), width: end - start, height: px(26.) },
                if self.project_mode() { "Projects" } else { "Terminals" },
                Style::Caption,
                Align::Start,
                c.secondary,
            );
        }
        if let Some(panel) = self.inspector() {
            p.fill(Rect { x: panel.x, width: line, ..panel }, 0., c.rule);
            p.fill(Rect { y: px(43.), height: line, ..panel }, 0., c.rule);
        }
        if let Some(line) = self.status_line() {
            line.draw(self, &mut p, theme);
        }
        for (button, r) in self.navigation() {
            let Button::Tool(tool) = button else { continue };
            let enabled = match tool {
                Tool::Back => self.history[0],
                Tool::Forward => self.history[1],
                _ => true,
            };
            let hover = enabled && self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            let actions = self.list_top() >= px(130.);
            if actions && tool == Tool::NewWorkspace {
                let group = Rect { width: r.width + px(29.), ..r };
                let lit = self.section == Some(tool);
                p.fill(group, 6., if hover && !lit { c.tile } else { c.group });
                if lit {
                    p.fill(r, 6., tint(accent, 32));
                }
                p.fill(Rect { x: r.x + r.width, y: r.y + px(6.), width: line, height: r.height - px(12.) }, 0., c.rule);
                let (icon, label) = self.creation();
                let (mark, ink) = self.creation_inks(theme);
                p.icon(Rect { x: r.x + px(4.), width: px(24.), ..r }, icon, mark);
                let text = Rect { x: r.x + px(31.), width: r.width - px(33.), ..r };
                let label = if label == tool.label() && self.create > text.width { SHORT } else { label };
                p.text(text, label, Style::Title, Align::Start, ink);
                continue;
            }
            let active = if matches!(tool,Tool::Files|Tool::Servers|Tool::Ports|Tool::Changes) && self.inspector().is_some()
                && !matches!(self.section,Some(Tool::Changes|Tool::Servers|Tool::Ports)) {
                self.inspector_section.unwrap_or(Tool::Files)==tool
            }else{self.section == Some(tool)
                || self.section.is_none()
                    && match tool {
                        Tool::Projects => self.project_mode(),
                        Tool::TerminalList => !self.project_mode(),
                        _ => false,
                    }};
            if active {
                p.fill(r, 6., tint(accent, 32));
            } else if hover || tool == Tool::Search {
                p.fill(r, 6., if hover { c.tile } else { c.group });
            }
            let ink = if !enabled {
                super::blend(c.window, tint(c.secondary, 94))
            } else if active {
                accent
            } else if hover {
                c.label
            } else {
                c.secondary
            };
            if tool == Tool::Search {
                let key = if cfg!(target_os = "linux") { "Ctrl+Shift+O" } else { "⌘P" };
                p.find(r, "Quick open", key, ink);
                continue;
            }
            if actions && tool == Tool::AddFolder && r.width > px(26.) {
                p.icon(Rect { width: px(24.), ..r }, tool.icon(), ink);
                p.text(Rect { x: r.x + px(25.), width: r.width - px(25.), ..r }, OPEN, Style::Caption, Align::Start, ink);
                continue;
            }
            if tool == Tool::NewWorkspace && self.making.is_some() {
                p.icon(r, self.creation().0, self.creation_inks(theme).0);
                continue;
            }
            let icon = if actions && tool == Tool::Workspaces { Icon::Down } else { tool.icon() };
            p.icon(r, icon, ink);
            if tool == Tool::Agents {
                let (waiting, _) = self.navigation_counts();
                if waiting > 0 {
                    let dot = Rect { x: r.x + r.width - px(9.), y: r.y + px(3.), width: px(6.), height: px(6.) };
                    p.fill(dot, 3., tint(c.status[2], 255));
                }
            }
        }
    }
}

impl Bar {
    /// Nothing to make a workspace in yet: a folder comes first.
    fn no_projects(&self) -> bool {
        self.projects.ready && self.projects.workspaces.is_empty()
    }

    /// What the button for a new workspace does now. A form that was put
    /// away is shown again by it.
    pub(super) fn creation(&self) -> (Icon, &'static str) {
        match self.making {
            Some(Making::Underway) => (Icon::Plus, "Creating…"),
            Some(Making::Failed) => (Icon::Problem, "Not created"),
            None if self.no_projects() => (Icon::Folder, Tool::AddFolder.label()),
            None => (Icon::Plus, Tool::NewWorkspace.label()),
        }
    }

    /// Of its icon and its label.
    pub(super) fn creation_inks(&self, theme: &Theme) -> (Rgb, Rgb) {
        let c = &theme.chrome;
        let loading = !self.projects.ready && self.projects.error.is_none();
        match self.making {
            Some(Making::Failed) => (theme.status_label("error"), c.label),
            None if !loading => (theme.accent(), c.label),
            _ => (c.secondary, c.secondary),
        }
    }

    pub(super) fn tool_tip(&self, tool: Tool) -> Cow<'static, str> {
        if tool != Tool::NewWorkspace {
            return Cow::Borrowed(tool.tip());
        }
        Cow::Borrowed(match self.making {
            Some(Making::Underway) => "Creating a workspace. Click to see its details",
            Some(Making::Failed) => "The workspace was not created. Click to see why",
            None if self.no_projects() => Tool::AddFolder.tip(),
            None => match self.creation_source() {
                Some(ws) => return Cow::Owned(format!("New workspace in {}", ws.project)),
                None => tool.tip(),
            },
        })
    }

    pub(super) fn row_subtitle(&self, id: u32) -> &str {
        let message = self.message(id);
        let Some(facts) = self
            .agent(id)
            .filter(|f| f.conversation && !message.is_empty() && f.questions == 0)
        else {
            return message;
        };
        match facts.status.as_str() {
            "blocked" => "Waiting for your reply",
            "working" if message.starts_with("Task · ") => "Working on your task",
            "working" => "Finding an answer",
            "done" if message.starts_with("Task · ") => "Task complete",
            "done" => "Answer ready",
            "error" => "Review the error",
            "idle" => "Stopped",
            _ => message,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{glyphs::Glyphs, sidebar::Shared};
    use desktop::font::Font;

    #[test]
    fn the_head_of_the_list_is_written_whole_at_every_width() {
        for scale in [1., 2.] {
            let mut glyphs = Glyphs::new(Font::monospaced(13.).expect("monospaced font"), scale);
            let mut bar = Bar::new(Shared::default());
            bar.projects.preview([(1, 1, "/Code/Orbit".to_owned())].into_iter());
            bar.projects.ready = true;
            for width in 220..=360 {
                bar.width = width as f64;
                bar.lay_out(((1200. * scale) as usize, (760. * scale) as usize), scale);
                bar.measure(&mut glyphs);
                let mut marks = Vec::new();
                bar.navigation_marks(&Theme::named("dark").unwrap(), &mut marks);
                let mut said = Vec::new();
                for mark in &marks {
                    if let Mark::Label { text, style, x, y, width: room, .. } = mark
                        && *x < bar.side()
                        && *y < bar.list_top()
                    {
                        said.push(text.as_ref());
                        assert!(glyphs.measured(text, *style) <= i32::from(*room), "{text} is cut at {width} points");
                    }
                }
                // All of it at the width a list starts with.
                if width == 260 {
                    for label in ["Projects", "Quick open", "New workspace", "Open"] {
                        assert!(said.contains(&label), "{said:?}");
                    }
                }
            }
        }
    }
}
